//! Ce que `richedit.h` déclare et que `windows-sys` ne fournit pas. L'en-tête aligne sur 4 octets.
pub const EM_EXLIMITTEXT: u32 = 0x0400 + 53;
pub const EM_GETCHARFORMAT: u32 = 0x0400 + 58;
pub const EM_GETPARAFORMAT: u32 = 0x0400 + 61;
pub const EM_PASTESPECIAL: u32 = 0x0400 + 64;
pub const EM_SETBKGNDCOLOR: u32 = 0x0400 + 67;
pub const EM_SETCHARFORMAT: u32 = 0x0400 + 68;
pub const EM_SETEVENTMASK: u32 = 0x0400 + 69;
pub const EM_SETPARAFORMAT: u32 = 0x0400 + 71;
pub const EM_STREAMIN: u32 = 0x0400 + 73;
pub const EM_STREAMOUT: u32 = 0x0400 + 74;
pub const ENM_CHANGE: u32 = 1;
pub const SF_RTF: usize = 2;
pub const SCF_DEFAULT: usize = 0;
pub const SCF_SELECTION: usize = 1;
pub const SCF_ALL: usize = 4;
pub const CFM_BOLD: u32 = 1;
pub const CFM_ITALIC: u32 = 2;
pub const CFM_UNDERLINE: u32 = 4;
pub const CFM_STRIKEOUT: u32 = 8;
pub const CFM_FACE: u32 = 0x2000_0000;
pub const CFM_COLOR: u32 = 0x4000_0000;
pub const CFM_SIZE: u32 = 0x8000_0000;
pub const PFM_OFFSET: u32 = 0x4;
pub const PFM_NUMBERING: u32 = 0x20;
pub const PFM_NUMBERINGTAB: u32 = 0x4000;
pub const PFN_BULLET: u16 = 1;

pub type Callback = unsafe extern "system" fn(cookie: usize, buf: *mut u8, n: i32, done: *mut i32) -> u32;

#[repr(C, packed(4))]
pub struct EditStream {
    pub cookie: usize,
    pub error: u32,
    pub callback: Callback,
}

#[repr(C)]
pub struct CharFormat {
    pub size: u32,
    pub mask: u32,
    pub effects: u32,
    pub height: i32,
    pub offset: i32,
    pub color: u32,
    pub charset: u8,
    pub pitch: u8,
    pub face: [u16; 32],
    pub weight: u16,
    pub spacing: i16,
    pub back_color: u32,
    pub lcid: u32,
    pub reserved: u32,
    pub style: i16,
    pub kerning: u16,
    pub underline_type: u8,
    pub animation: u8,
    pub rev_author: u8,
    pub underline_color: u8,
}

#[repr(C)]
pub struct ParaFormat {
    pub size: u32,
    pub mask: u32,
    pub numbering: u16,
    pub effects: u16,
    pub start_indent: i32,
    pub right_indent: i32,
    pub offset: i32,
    pub alignment: u16,
    pub tab_count: i16,
    pub tabs: [i32; 32],
    pub space_before: i32,
    pub space_after: i32,
    pub line_spacing: i32,
    pub style: i16,
    pub line_spacing_rule: u8,
    pub outline_level: u8,
    pub shading_weight: u16,
    pub shading_style: u16,
    pub numbering_start: u16,
    pub numbering_style: u16,
    pub numbering_tab: u16,
    pub border_space: u16,
    pub border_width: u16,
    pub borders: u16,
}

const _: () = assert!(size_of::<CharFormat>() == 116 && size_of::<ParaFormat>() == 188);
