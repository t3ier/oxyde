//! Décodage par WIC (Windows Imaging Component) : aucune bibliothèque d'images embarquée, les codecs sont ceux de Windows.
use super::{Frame, Image, apply_orientation};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, StructuredStorage::PROPVARIANT},
    },
    core::{Interface, PCWSTR, w},
};

use crate::wstr::wide_os as wide;

fn factory() -> Result<IWICImagingFactory, windows::core::Error> {
    thread_local! { static F: std::cell::RefCell<Option<IWICImagingFactory>> = const { std::cell::RefCell::new(None) }; }
    F.with(|f| {
        if f.borrow().is_none() {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // déjà initialisé par le programme : sans conséquence
                *f.borrow_mut() = Some(CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?);
            }
        }
        Ok(f.borrow().clone().unwrap())
    })
}

/// Un échec de WIC dit en français : codec absent, fichier illisible, introuvable.
pub fn explain_error(e: &windows::core::Error) -> String {
    match e.code().0 as u32 {
        0x8898_2F50 => "Format non pris en charge : le codec de Windows n'est pas installé (HEIC : extension « Extensions d'image HEIF » du Microsoft Store).".into(),
        0x8898_2F07 | 0x8898_2F60 | 0x8898_2F61 | 0x8898_2F62 | 0x8898_2F63 | 0x8898_2F78 | 0x8898_2F7B | 0x8898_2F8A | 0x8898_2F8B | 0x8898_2F8C | 0x8898_2F8D | 0x8898_2F8E | 0x8898_2F70 | 0x8898_2F71 | 0x8898_2F72 | 0x8898_2F73 | 0x8898_2F74 => {
            "Ce fichier est illisible ou abîmé : ce n'est pas une image que Windows sait lire.".into()
        }
        0x8007_0002 | 0x8007_0003 => "Fichier introuvable.".into(),
        0x8007_0020 | 0x8007_0005 => "Fichier verrouillé ou accès refusé.".into(),
        c => format!("Impossible d'ouvrir l'image (code 0x{c:08X})."),
    }
}

type R<T> = Result<T, windows::core::Error>;

fn read_u32(r: &IWICMetadataQueryReader, name: PCWSTR) -> Option<u32> {
    let mut pv = PROPVARIANT::default();
    unsafe { r.GetMetadataByName(name, &mut pv).ok()? };
    u16::try_from(&pv).map(u32::from).ok().or_else(|| u32::try_from(&pv).ok())
}

/// L'orientation EXIF (1 à 8), 1 si absente.
fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    let Ok(r) = (unsafe { frame.GetMetadataQueryReader() }) else { return 1 };
    for n in [w!("System.Photo.Orientation"), w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")] {
        if let Some(v) = read_u32(&r, n).filter(|v| (1..=8).contains(v)) {
            return v as u16;
        }
    }
    1
}

/// Une image de WIC en BGRA prémultiplié, réduite à `max_side` au plus (réduction de qualité Fant : la mémoire reste faible
/// même pour une photo de 100 millions de pixels).
///
/// `turn` : retournement / rotation faits par WIC avant la copie (flux, sans second tampon de pixels côté programme).
fn pixels(f: &IWICImagingFactory, frame: &IWICBitmapFrameDecode, max_side: u32, turn: Option<WICBitmapTransformOptions>) -> R<(Vec<u8>, u32, u32)> {
    unsafe {
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        let mut src: IWICBitmapSource = frame.cast()?;
        let (mut nw, mut nh) = (w, h);
        if w.max(h) > max_side {
            let k = max_side as f64 / w.max(h) as f64;
            nw = ((w as f64 * k).round() as u32).max(1);
            nh = ((h as f64 * k).round() as u32).max(1);
            let sc = f.CreateBitmapScaler()?;
            sc.Initialize(&src, nw, nh, WICBitmapInterpolationModeFant)?;
            src = sc.cast()?;
        }
        if let Some(t) = turn {
            let r = f.CreateBitmapFlipRotator()?;
            r.Initialize(&src, t)?;
            src = r.cast()?;
            if t == WICBitmapTransformRotate90 || t == WICBitmapTransformRotate270 {
                std::mem::swap(&mut nw, &mut nh);
            }
        }
        let conv = f.CreateFormatConverter()?;
        conv.Initialize(&src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; nw as usize * nh as usize * 4];
        conv.CopyPixels(std::ptr::null(), nw * 4, &mut px)?;
        Ok((px, nw, nh))
    }
}

/// Source-over de `src` (prémultiplié, `sw` x `sh`) sur `canvas` (`cw` x `ch`) en (`x`, `y`).
fn blit(canvas: &mut [u8], cw: usize, ch: usize, src: &[u8], sw: usize, sh: usize, x: usize, y: usize) {
    for j in 0..sh.min(ch.saturating_sub(y)) {
        for i in 0..sw.min(cw.saturating_sub(x)) {
            let (s, d) = ((j * sw + i) * 4, ((y + j) * cw + x + i) * 4);
            let a = 255 - src[s + 3] as u32;
            for k in 0..4 {
                canvas[d + k] = (src[s + k] as u32 + canvas[d + k] as u32 * a / 255).min(255) as u8;
            }
        }
    }
}

/// Un GIF animé : chaque image est recomposée sur la toile (disposition « laisser », « effacer » ou « restaurer »).
fn gif(f: &IWICImagingFactory, dec: &IWICBitmapDecoder, n: u32, first: (u32, u32)) -> R<Option<Image>> {
    unsafe {
        let r = dec.GetMetadataQueryReader().ok();
        let (cw, ch) = match r.as_ref().map(|r| (read_u32(r, w!("/logscrdesc/Width")), read_u32(r, w!("/logscrdesc/Height")))) {
            Some((Some(w), Some(h))) if w > 0 && h > 0 => (w, h),
            _ => first,
        };
        if cw.max(ch) > 2048 || cw as u64 * ch as u64 * 4 * 2 > 64 << 20 {
            return Ok(None); // trop lourd à animer : image fixe
        }
        let (cwu, chu) = (cw as usize, ch as usize);
        let budget = (64usize << 20) / (cwu * chu * 4);
        let mut canvas = vec![0u8; cwu * chu * 4];
        let mut frames = Vec::new();
        for i in 0..n.min(budget as u32) {
            // un fichier coupé montre les images déjà lues
            let fr = match dec.GetFrame(i) {
                Ok(fr) => fr,
                Err(_) if i > 0 => break,
                Err(e) => return Err(e),
            };
            let (mut fw, mut fh) = (0u32, 0u32);
            fr.GetSize(&mut fw, &mut fh)?;
            if fw as u64 * fh as u64 * 4 > 64 << 20 {
                return Ok(None); // sous-image démesurée : image fixe, réduite au décodage
            }
            let q = fr.GetMetadataQueryReader().ok();
            let get = |name: PCWSTR| q.as_ref().and_then(|q| read_u32(q, name));
            let (fx, fy) = (get(w!("/imgdesc/Left")).unwrap_or(0) as usize, get(w!("/imgdesc/Top")).unwrap_or(0) as usize);
            let (px, sw, sh) = match pixels(f, &fr, u32::MAX, None) {
                Ok(p) => p,
                Err(_) if i > 0 => break,
                Err(e) => return Err(e),
            };
            let delay = get(w!("/grctlext/Delay")).unwrap_or(10);
            let dispose = get(w!("/grctlext/Disposal")).unwrap_or(0);
            let before = (dispose == 3).then(|| canvas.clone());
            blit(&mut canvas, cwu, chu, &px, sw as usize, sh as usize, fx, fy);
            frames.push(Frame { px: canvas.clone(), delay_ms: if delay <= 1 { 100 } else { delay * 10 } });
            match dispose {
                2 if fx < cwu => {
                    for j in 0..(sh as usize).min(chu.saturating_sub(fy)) {
                        let a = ((fy + j) * cwu + fx) * 4;
                        let len = ((sw as usize).min(cwu.saturating_sub(fx))) * 4;
                        canvas[a..a + len].fill(0);
                    }
                }
                3 => canvas = before.unwrap_or(canvas),
                _ => {}
            }
        }
        Ok(Some(Image::new(cw as i32, ch as i32, cw, ch, frames)))
    }
}

/// Ouvre une image. `max_side` : plus grand côté gardé en mémoire (au-delà, WIC réduit pendant le décodage) ;
/// `animate` : décoder toutes les images d'un GIF animé.
pub fn decode(path: &Path, max_side: u32, animate: bool) -> Result<Image, String> {
    let go = || -> R<Image> {
        let f = factory()?;
        unsafe {
            let dec = f.CreateDecoderFromFilename(PCWSTR(wide(path).as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let n = dec.GetFrameCount()?;
            let frame = dec.GetFrame(0)?;
            let (mut sw, mut sh) = (0u32, 0u32);
            frame.GetSize(&mut sw, &mut sh)?;
            if animate && n > 1 && dec.GetContainerFormat()? == GUID_ContainerFormatGif
                && let Some(img) = gif(&f, &dec, n, (sw, sh))? {
                    return Ok(img);
                }
            let o = orientation(&frame);
            // les rotations et miroirs simples se font dans WIC ; les transpositions (5, 7), rares, passent par le code
            let turn = match o {
                2 => Some(WICBitmapTransformFlipHorizontal),
                3 => Some(WICBitmapTransformRotate180),
                4 => Some(WICBitmapTransformFlipVertical),
                6 => Some(WICBitmapTransformRotate90),
                8 => Some(WICBitmapTransformRotate270),
                _ => None,
            };
            let (px, w, h) = pixels(&f, &frame, max_side, turn)?;
            let (px, w, h) = if turn.is_some() { (px, w as usize, h as usize) } else { apply_orientation(px, w as usize, h as usize, o) };
            let (osw, osh) = if o >= 5 { (sh, sw) } else { (sw, sh) };
            Ok(Image::new(w as i32, h as i32, osw, osh, vec![Frame { px, delay_ms: 0 }]))
        }
    };
    go().map_err(|e| explain_error(&e))
}
