//! Photos HEIC / HEIF (0.31) : la caisse `image` ne les lit pas et Typst non plus. Elles sont
//! converties en JPEG **à l'import**, par WIC de Windows (extension « Extensions d'images HEIF »
//! du Microsoft Store et codec HEVC, présents sur beaucoup de postes Windows 11) : seul le JPEG
//! entre dans l'audit. Mêmes règles que `prepareImage` de `src/audit/images.ts` pour les autres
//! photos : orientation de la photo appliquée, plus grand côté réduit à [`COTE_MAX`].

/// Plus grand côté d'une photo gardée dans l'audit (`MAX_SIDE` de `src/audit/images.ts`).
pub const COTE_MAX: u32 = 2200;
/// Qualité du JPEG produit (0 à 1, échelle de WIC).
pub const QUALITE: f32 = 0.85;

/// Extension (déjà en minuscules, réduite aux lettres) d'une photo HEIC / HEIF.
pub fn est_heic(extension: &str) -> bool {
    matches!(extension, "heic" | "heif")
}

/// Extension du fichier écrit dans la session pour une extension admise : `jpeg`, `heic` et
/// `heif` deviennent `jpg` (une photo HEIC est gardée en JPEG), les autres restent.
pub fn extension_gardee(extension: &str) -> &str {
    if extension == "jpeg" || est_heic(extension) { "jpg" } else { extension }
}

/// Taille après réduction : le plus grand côté ramené à [`COTE_MAX`], proportions gardées,
/// jamais agrandie, jamais nulle.
pub fn dimensions_reduites(largeur: u32, hauteur: u32) -> (u32, u32) {
    let cote = largeur.max(hauteur);
    if cote <= COTE_MAX {
        return (largeur, hauteur);
    }
    let echelle = COTE_MAX as f64 / cote as f64;
    let reduire = |n: u32| ((n as f64 * echelle).round() as u32).max(1);
    (reduire(largeur), reduire(hauteur))
}

/// Orientation (numérotation EXIF, `System.Photo.Orientation`, 1 à 8) → rotation horaire en
/// degrés puis retournement horizontal, dans l'ordre où WIC les applique
/// (`WICBitmapTransformOptions` : rotation d'abord). Valeur inconnue : rien.
pub fn transformation(orientation: u16) -> (u16, bool) {
    match orientation {
        2 => (0, true),
        3 => (180, false),
        4 => (180, true),
        5 => (90, true),
        6 => (90, false),
        7 => (270, true),
        8 => (270, false),
        _ => (0, false),
    }
}

/// Convertit une photo HEIC / HEIF en JPEG. `Err` (texte technique, jamais montré tel quel) si
/// WIC ne sait pas la lire : extension HEIF ou codec HEVC absents, fichier abîmé.
pub fn en_jpeg(octets: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        wic::convertir(octets).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = octets;
        Err("WIC n'existe que sous Windows".into())
    }
}

#[cfg(windows)]
mod wic {
    use windows::core::{w, Interface, Result, PWSTR};
    use windows::Win32::Foundation::{E_FAIL, HGLOBAL};
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PropVariantClear, PROPBAG2, PROPVARIANT};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STREAM_SEEK_SET};
    use windows::Win32::System::Variant::{VARIANT, VT_R4, VT_UI2};

    /// Dans un fil à soi : COM y est initialisé en multifil sans rien supposer du fil appelant.
    pub fn convertir(octets: &[u8]) -> Result<Vec<u8>> {
        std::thread::scope(|portee| {
            portee
                .spawn(|| unsafe {
                    let init = CoInitializeEx(None, COINIT_MULTITHREADED);
                    // les objets COM sont tous libérés à la sortie de `dans_le_fil`, avant CoUninitialize
                    let resultat = dans_le_fil(octets);
                    if init.is_ok() {
                        CoUninitialize();
                    }
                    resultat
                })
                .join()
                .unwrap_or_else(|_| Err(E_FAIL.into()))
        })
    }

    unsafe fn dans_le_fil(octets: &[u8]) -> Result<Vec<u8>> {
        unsafe {
            let fabrique: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let entree = fabrique.CreateStream()?;
            entree.InitializeFromMemory(octets)?;
            let decodeur = fabrique.CreateDecoderFromStream(&entree, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let image = decodeur.GetFrame(0)?;
            let orientation = orientation(&image);
            let (mut largeur, mut hauteur) = (0, 0);
            image.GetSize(&mut largeur, &mut hauteur)?;

            // réduction, puis pixels mis en mémoire avant la rotation (une rotation sur la chaîne
            // paresseuse relirait l'image décodée colonne par colonne)
            let mut source: IWICBitmapSource = image.cast()?;
            let (l, h) = super::dimensions_reduites(largeur, hauteur);
            if (l, h) != (largeur, hauteur) {
                let reducteur = fabrique.CreateBitmapScaler()?;
                reducteur.Initialize(&source, l, h, WICBitmapInterpolationModeFant)?;
                source = reducteur.cast()?;
            }
            let convertisseur = fabrique.CreateFormatConverter()?;
            convertisseur.Initialize(&source, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut source: IWICBitmapSource = fabrique.CreateBitmapFromSource(&convertisseur, WICBitmapCacheOnLoad)?.cast()?;
            let (degres, retourner) = super::transformation(orientation);
            let rotation = match degres {
                90 => WICBitmapTransformRotate90.0,
                180 => WICBitmapTransformRotate180.0,
                270 => WICBitmapTransformRotate270.0,
                _ => WICBitmapTransformRotate0.0,
            };
            let options = WICBitmapTransformOptions(rotation | if retourner { WICBitmapTransformFlipHorizontal.0 } else { 0 });
            if options != WICBitmapTransformRotate0 {
                let pivot = fabrique.CreateBitmapFlipRotator()?;
                pivot.Initialize(&source, options)?;
                source = pivot.cast()?;
            }

            // encodage JPEG dans un flux en mémoire
            let flux = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let encodeur = fabrique.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
            encodeur.Initialize(&flux, WICBitmapEncoderNoCache)?;
            let (mut cadre, mut options_cadre) = (None, None);
            encodeur.CreateNewFrame(&mut cadre, &mut options_cadre)?;
            let cadre: IWICBitmapFrameEncode = cadre.ok_or(E_FAIL)?;
            if let Some(sac) = &options_cadre {
                let mut nom: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
                let propriete = PROPBAG2 { pstrName: PWSTR(nom.as_mut_ptr()), ..Default::default() };
                let mut valeur = VARIANT::default();
                (*valeur.Anonymous.Anonymous).vt = VT_R4;
                (*valeur.Anonymous.Anonymous).Anonymous.fltVal = super::QUALITE;
                sac.Write(1, &propriete, &valeur)?;
            }
            cadre.Initialize(options_cadre.as_ref())?;
            let (mut l, mut h) = (0, 0);
            source.GetSize(&mut l, &mut h)?;
            cadre.SetSize(l, h)?;
            let mut format = GUID_WICPixelFormat24bppBGR;
            cadre.SetPixelFormat(&mut format)?;
            cadre.WriteSource(&source, std::ptr::null())?;
            cadre.Commit()?;
            encodeur.Commit()?;

            // relecture du flux
            flux.Seek(0, STREAM_SEEK_SET, None)?;
            let mut jpeg = Vec::new();
            let mut morceau = vec![0u8; 1 << 16];
            loop {
                let mut lus = 0u32;
                flux.Read(morceau.as_mut_ptr().cast(), morceau.len() as u32, Some(&mut lus)).ok()?;
                if lus == 0 {
                    break;
                }
                jpeg.extend_from_slice(&morceau[..lus as usize]);
            }
            Ok(jpeg)
        }
    }

    /// Orientation de la photo : propriété HEIF de WIC, sinon l'orientation EXIF ; 1 (rien à
    /// faire) si aucune ne se lit.
    unsafe fn orientation(image: &IWICBitmapFrameDecode) -> u16 {
        unsafe {
            let Ok(lecteur) = image.GetMetadataQueryReader() else { return 1 };
            for requete in [w!("/heifProps/{ushort=1}"), w!("System.Photo.Orientation"), w!("/ifd/{ushort=274}")] {
                let mut valeur = PROPVARIANT::default();
                if lecteur.GetMetadataByName(requete, &mut valeur).is_ok() {
                    let lue = (valeur.Anonymous.Anonymous.vt == VT_UI2).then(|| valeur.Anonymous.Anonymous.Anonymous.uiVal);
                    let _ = PropVariantClear(&mut valeur);
                    if let Some(n @ 1..=8) = lue {
                        return n;
                    }
                }
            }
            1
        }
    }
}
