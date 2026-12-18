//! Moteur d'images partagé par la visionneuse (`rust-photos`) et l'aperçu par la barre d'espace de l'explorateur.
//!
//! Trois couches : des fonctions pures (extensions, ordre naturel, orientation, rotation, texte, tailles et dates : testées sans
//! fenêtre), le dessin par GDI+ (`windows-sys`, déjà là), et le décodage par WIC (`wic`, derrière la fonctionnalité `imgview` :
//! seul code qui tire la caisse `windows`). Les pixels sont toujours en BGRA prémultiplié (le format de GDI+ et de WIC).
use std::path::{Path, PathBuf};
use windows_sys::Win32::Graphics::{
    Gdi::HDC,
    GdiPlus::{
        GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipCreateImageAttributes, GdipDeleteGraphics, GdipDisposeImage, GdipDisposeImageAttributes, GdipDrawImageRectRect, GdipRotateWorldTransform,
        GdipSetImageAttributesWrapMode, GdipSetInterpolationMode, GdipSetPixelOffsetMode, GdipTranslateWorldTransform, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpGraphics, GpImage, GpImageAttributes,
        InterpolationModeHighQualityBicubic, InterpolationModeNearestNeighbor, MatrixOrderPrepend, PixelOffsetModeHalf, UnitPixel, WrapModeTileFlipXY,
    },
};

/// PixelFormat32bppPARGB (gdipluspixelformats.h).
const PARGB: i32 = 0x000E_200B;

#[cfg(feature = "imgview")]
mod wic;
#[cfg(feature = "imgview")]
pub use wic::{decode, explain_error};

/// Les formats que la visionneuse ouvre (WIC ; HEIC / AVIF / WebP seulement si l'extension de codec de Windows est là).
pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "dib", "ico", "tif", "tiff", "webp", "heic", "heif", "avif", "jxr", "wdp"];

/// Ce que l'aperçu de l'explorateur montre en texte brut.
pub const TEXT_EXTS: &[&str] = &[
    "txt", "md", "markdown", "log", "json", "xml", "ini", "cfg", "conf", "toml", "yaml", "yml", "csv", "tsv", "rs", "py", "js", "ts", "html", "htm", "css", "c", "h", "cpp", "hpp", "cs", "java", "go",
    "sh", "bat", "cmd", "ps1", "sql", "reg", "inf", "gitignore", "svg", "tex", "rst",
];

/// Le nom d'Oxyde Photos dans `HKCU\Software\RegisteredApplications` : l'installeur l'inscrit, la visionneuse ouvre la page
/// « Applications par défaut » de Windows sur cette fiche (`ms-settings:defaultapps?registeredAppUser=<nom>`).
pub const REGISTERED_NAME: &str = "OxydePhotos";

/// Où l'installeur met la visionneuse : `%ProgramFiles%\oxyde-photos\oxyde-photos.exe` (le nom du fichier est aussi celui de la
/// clé `Applications\<nom>` du registre). `None` quand le module n'est pas activé.
pub fn viewer_exe() -> Option<PathBuf> {
    std::env::var_os("ProgramFiles").map(|pf| PathBuf::from(pf).join(r"oxyde-photos\oxyde-photos.exe")).filter(|p| p.is_file())
}

/// L'extension en minuscules, sans le point ("" si le fichier n'en a pas).
pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_image(p: &Path) -> bool {
    IMAGE_EXTS.contains(&ext_of(p).as_str())
}

pub fn is_text(p: &Path) -> bool {
    let e = ext_of(p);
    TEXT_EXTS.contains(&e.as_str()) || (e.is_empty() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
}

/// L'ordre de l'Explorateur : « img2 » avant « img10 » (StrCmpLogicalW, celui du shell lui-même).
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use windows_sys::Win32::UI::Shell::StrCmpLogicalW;
    let (wa, wb): (Vec<u16>, Vec<u16>) = (a.encode_utf16().chain([0]).collect(), b.encode_utf16().chain([0]).collect());
    unsafe { StrCmpLogicalW(wa.as_ptr(), wb.as_ptr()) }.cmp(&0)
}

/// Les images du dossier de `p` dans l'ordre naturel, et la place de `p` dans cette liste (0 si absent).
pub fn siblings(p: &Path) -> (Vec<PathBuf>, usize) {
    let Some(dir) = p.parent().filter(|d| !d.as_os_str().is_empty()) else { return (vec![p.to_path_buf()], 0) };
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|f| is_image(f) && f.is_file()).collect()).unwrap_or_default();
    v.sort_by(|a, b| natural_cmp(&a.file_name().unwrap_or_default().to_string_lossy(), &b.file_name().unwrap_or_default().to_string_lossy()));
    let at = v.iter().position(|f| f.file_name().map(|n| n.to_ascii_lowercase()) == p.file_name().map(|n| n.to_ascii_lowercase()));
    match at {
        Some(i) => (v, i),
        None => {
            v.insert(0, p.to_path_buf());
            (v, 0)
        }
    }
}

// ---- Pixels : orientation et rotation ----------------------------------------------------------------------------------

fn pixel_map(px: &[u8], w: usize, h: usize, nw: usize, nh: usize, at: impl Fn(usize, usize) -> (usize, usize)) -> Vec<u8> {
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = at(x, y);
            let (s, d) = ((y * w + x) * 4, (ny * nw + nx) * 4);
            out[d..d + 4].copy_from_slice(&px[s..s + 4]);
        }
    }
    out
}

/// Un quart de tour vers la droite.
pub fn rot_cw(px: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    (pixel_map(px, w, h, h, w, |x, y| (h - 1 - y, x)), h, w)
}

pub fn flip_h(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    pixel_map(px, w, h, w, h, |x, y| (w - 1 - x, y))
}

pub fn flip_v(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    pixel_map(px, w, h, w, h, |x, y| (x, h - 1 - y))
}

/// Un quart de tour vers la gauche.
pub fn rot_ccw(px: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    (pixel_map(px, w, h, h, w, |x, y| (y, w - 1 - x)), h, w)
}

/// `n` quarts de tour vers la droite (n modulo 4). Une seule allocation, quel que soit `n` (pas de copie intermédiaire).
pub fn rotate_quarters(px: &[u8], w: usize, h: usize, n: i32) -> (Vec<u8>, usize, usize) {
    match n.rem_euclid(4) {
        1 => rot_cw(px, w, h),
        2 => (pixel_map(px, w, h, w, h, |x, y| (w - 1 - x, h - 1 - y)), w, h),
        3 => rot_ccw(px, w, h),
        _ => (px.to_vec(), w, h),
    }
}

/// Applique l'orientation EXIF (1 à 8) : après, l'image est dans le sens où la prise de vue l'a voulue.
pub fn apply_orientation(px: Vec<u8>, w: usize, h: usize, o: u16) -> (Vec<u8>, usize, usize) {
    match o {
        2 => (flip_h(&px, w, h), w, h),
        3 => rotate_quarters(&px, w, h, 2),
        4 => (flip_v(&px, w, h), w, h),
        5 => {
            let (p, nw, nh) = rot_cw(&px, w, h);
            (flip_h(&p, nw, nh), nw, nh)
        }
        6 => rot_cw(&px, w, h),
        7 => {
            let (p, nw, nh) = rot_cw(&px, w, h);
            (flip_v(&p, nw, nh), nw, nh)
        }
        8 => rotate_quarters(&px, w, h, 3),
        _ => (px, w, h),
    }
}

// ---- Texte ---------------------------------------------------------------------------------------------------------------

/// Décode un fichier texte : BOM UTF-8 / UTF-16, sinon UTF-8, sinon Windows-1252. `cut` : la lecture a été coupée, on retire
/// un caractère UTF-8 resté en suspens au bout.
pub fn decode_text(b: &[u8], cut: bool) -> String {
    if let Some(r) = b.strip_prefix(&[0xFF, 0xFE]).or_else(|| b.strip_prefix(&[0xFE, 0xFF])) {
        let be = b[0] == 0xFE;
        let u: Vec<u16> = r.as_chunks::<2>().0.iter().map(|&c| if be { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) }).collect();
        return String::from_utf16_lossy(&u);
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(e) if cut && e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(),
        Err(_) => b.iter().map(|&c| if (0x80..0xA0).contains(&c) { '\u{FFFD}' } else { c as char }).collect(),
    }
}

/// Le début d'un fichier texte (au plus `max` octets) et « il y en a plus » ; Err si ce n'est visiblement pas du texte.
pub fn read_text(p: &Path, max: usize) -> Result<(String, bool), String> {
    use std::io::Read;
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut b = Vec::new();
    f.take(max as u64 + 1).read_to_end(&mut b).map_err(|e| e.to_string())?;
    let cut = b.len() > max;
    b.truncate(max);
    let utf16 = b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]);
    if !utf16 && b.contains(&0) {
        return Err("Ce fichier n'est pas du texte.".into());
    }
    Ok((decode_text(&b, cut), cut))
}

// ---- Tailles et dates en français -----------------------------------------------------------------------------------------

pub fn date_fmt(y: u16, mo: u16, d: u16, h: u16, mi: u16) -> String {
    format!("{d:02}/{mo:02}/{y} {h:02}:{mi:02}")
}

/// La date de modification d'un fichier, à l'heure locale : « 03/07/2025 14:32 ».
pub fn modified_text(p: &Path) -> Option<String> {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
    let t = std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    let ticks = t.as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut local, mut st): (FILETIME, SYSTEMTIME) = unsafe { std::mem::zeroed() };
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local) == 0 || FileTimeToSystemTime(&local, &mut st) == 0 {
            return None;
        }
    }
    Some(date_fmt(st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute))
}

// ---- Image décodée et dessin GDI+ --------------------------------------------------------------------------------------------

/// Une image de l'animation (une seule pour une image fixe) : pixels BGRA prémultipliés, `w * h * 4` octets.
pub struct Frame {
    pub px: Vec<u8>,
    pub delay_ms: u32,
}

pub struct Image {
    pub w: i32,
    pub h: i32,
    /// Taille d'origine du fichier (le décodage peut avoir réduit l'image).
    pub src_w: u32,
    pub src_h: u32,
    pub frames: Vec<Frame>,
    gp: std::cell::RefCell<Vec<usize>>,
}

impl Image {
    pub fn new(w: i32, h: i32, src_w: u32, src_h: u32, frames: Vec<Frame>) -> Image {
        Image { w, h, src_w, src_h, frames, gp: Default::default() }
    }

    /// L'image GDI+ de la `i`-ème image : créée une fois, elle lit directement les pixels de `frames`.
    fn bitmap(&self, i: usize) -> *mut GpBitmap {
        let mut g = self.gp.borrow_mut();
        if g.is_empty() {
            g.resize(self.frames.len(), 0);
        }
        let i = i.min(self.frames.len().saturating_sub(1));
        if g[i] == 0 {
            let mut b: *mut GpBitmap = std::ptr::null_mut();
            unsafe { GdipCreateBitmapFromScan0(self.w, self.h, self.w * 4, PARGB, self.frames[i].px.as_ptr() as *mut u8, &mut b) };
            g[i] = b as usize;
        }
        g[i] as *mut GpBitmap
    }

    /// Dessine l'image `i` centrée en (`cx`, `cy`), agrandie de `zoom`, tournée de `quarters` quarts de tour vers la droite.
    /// `smooth` : lissage de qualité ; sinon le plus proche voisin (pixels visibles, utile en gros plan).
    ///
    /// # Safety
    /// `hdc` doit être un contexte de périphérique valide.
    #[allow(clippy::too_many_arguments)] // one GDI+ draw call: position, zoom, rotation, quality
    pub unsafe fn paint(&self, hdc: HDC, i: usize, cx: f32, cy: f32, zoom: f32, quarters: i32, smooth: bool) {
        unsafe {
            let b = self.bitmap(i);
            if b.is_null() {
                return;
            }
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            GdipCreateFromHDC(hdc, &mut g);
            if g.is_null() {
                return;
            }
            GdipSetInterpolationMode(g, if smooth { InterpolationModeHighQualityBicubic } else { InterpolationModeNearestNeighbor });
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            GdipTranslateWorldTransform(g, cx, cy, MatrixOrderPrepend);
            GdipRotateWorldTransform(g, 90.0 * quarters.rem_euclid(4) as f32, MatrixOrderPrepend);
            let (dw, dh) = (self.w as f32 * zoom, self.h as f32 * zoom);
            let mut ia: *mut GpImageAttributes = std::ptr::null_mut();
            GdipCreateImageAttributes(&mut ia);
            GdipSetImageAttributesWrapMode(ia, WrapModeTileFlipXY, 0, 0); // pas de bord estompé
            GdipDrawImageRectRect(g, b as *mut GpImage, -dw / 2.0, -dh / 2.0, dw, dh, 0.0, 0.0, self.w as f32, self.h as f32, UnitPixel, ia, 0, std::ptr::null_mut());
            GdipDisposeImageAttributes(ia);
            GdipDeleteGraphics(g);
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        for &b in self.gp.borrow().iter().filter(|&&b| b != 0) {
            unsafe { GdipDisposeImage(b as *mut GpImage) };
        }
    }
}

/// Démarre GDI+ pour le processus (à appeler une fois, avant tout dessin).
pub fn gdip_start() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
        GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    });
}

/// Le zoom qui fait entrer `iw` x `ih` (déjà tournée) dans `aw` x `ah`, sans jamais agrandir au-delà de 1 pour « ajuster ».
pub fn fit_zoom(iw: f32, ih: f32, aw: f32, ah: f32) -> f32 {
    if iw <= 0.0 || ih <= 0.0 {
        return 1.0;
    }
    (aw / iw).min(ah / ih).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(n: usize) -> Vec<u8> {
        (0..n as u8).flat_map(|i| [i, 0, 0, 255]).collect()
    }
    fn ids(v: &[u8]) -> Vec<u8> {
        v.chunks(4).map(|c| c[0]).collect()
    }

    // 3 colonnes x 2 lignes :  0 1 2 / 3 4 5
    #[test]
    fn rotation_a_quarter_turn_right() {
        let (p, w, h) = rot_cw(&px(6), 3, 2);
        assert_eq!((w, h), (2, 3));
        assert_eq!(ids(&p), vec![3, 0, 4, 1, 5, 2]);
        let (p, w, h) = rotate_quarters(&px(6), 3, 2, 4);
        assert_eq!((w, h, ids(&p)), (3, 2, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(ids(&rotate_quarters(&px(6), 3, 2, -1).0), ids(&rotate_quarters(&px(6), 3, 2, 3).0));
    }

    #[test]
    fn exif_orientations_follow_the_spec() {
        let o = |n| {
            let (p, w, h) = apply_orientation(px(6), 3, 2, n);
            (w, h, ids(&p))
        };
        assert_eq!(o(1), (3, 2, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(o(2), (3, 2, vec![2, 1, 0, 5, 4, 3]));
        assert_eq!(o(3), (3, 2, vec![5, 4, 3, 2, 1, 0]));
        assert_eq!(o(4), (3, 2, vec![3, 4, 5, 0, 1, 2]));
        assert_eq!(o(5), (2, 3, vec![0, 3, 1, 4, 2, 5])); // transposition
        assert_eq!(o(6), (2, 3, vec![3, 0, 4, 1, 5, 2]));
        assert_eq!(o(7), (2, 3, vec![5, 2, 4, 1, 3, 0])); // transversale
        assert_eq!(o(8), (2, 3, vec![2, 5, 1, 4, 0, 3]));
        assert_eq!(o(0), o(1));
    }

    #[test]
    fn natural_order_like_explorer() {
        assert_eq!(natural_cmp("img2.jpg", "img10.jpg"), std::cmp::Ordering::Less);
        assert_eq!(natural_cmp("B.png", "a.png"), std::cmp::Ordering::Greater);
        assert_eq!(natural_cmp("x", "X"), std::cmp::Ordering::Equal);
    }

    #[test]
    fn extensions() {
        assert!(is_image(Path::new(r"C:\a\Photo.JPG")) && is_image(Path::new("x.webp")) && !is_image(Path::new("x.txt")));
        assert!(is_text(Path::new("a.RS")) && is_text(Path::new(".gitignore")) && !is_text(Path::new("a.png")) && !is_text(Path::new("Makefile")));
    }

    #[test]
    fn text_decoding() {
        assert_eq!(decode_text("été".as_bytes(), false), "été");
        assert_eq!(decode_text(&[0xEF, 0xBB, 0xBF, b'a'], false), "a");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'h', 0, 0xE9, 0], false), "hé");
        assert_eq!(decode_text(&[b'a', 0xE9], false), "aé"); // Windows-1252
        let cut = &"é".as_bytes()[..1];
        assert_eq!(decode_text([b"ab", cut].concat().as_slice(), true), "ab");
    }

    #[test]
    fn french_dates() {
        assert_eq!(date_fmt(2025, 7, 3, 9, 5), "03/07/2025 09:05");
    }

    #[test]
    fn fit_never_enlarges() {
        assert_eq!(fit_zoom(100.0, 50.0, 400.0, 400.0), 1.0);
        assert_eq!(fit_zoom(800.0, 400.0, 400.0, 400.0), 0.5);
        assert_eq!(fit_zoom(400.0, 800.0, 400.0, 200.0), 0.25);
    }

    #[test]
    fn siblings_in_natural_order() {
        let d = std::env::temp_dir().join(format!("oxyde-imgview-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        for n in ["b10.png", "b2.png", "a.jpg", "note.txt"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let (v, i) = siblings(&d.join("B2.PNG"));
        let names: Vec<String> = v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["a.jpg", "b2.png", "b10.png"]);
        assert_eq!(i, 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
