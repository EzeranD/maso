// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CStr, CString},
    fmt,
};

use ffmsys::{
    AVAlphaMode, AVChromaLocation, AVColorPrimaries, AVColorRange, AVColorSpace,
    AVColorTransferCharacteristic, AVFieldOrder, AVPictureType, av_alpha_mode_from_name,
    av_alpha_mode_name, av_chroma_location_from_name, av_chroma_location_name,
    av_color_primaries_from_name, av_color_primaries_name, av_color_range_from_name,
    av_color_range_name, av_color_space_from_name, av_color_space_name,
    av_color_transfer_from_name, av_color_transfer_name,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorPrimaries {
    Reserved0,
    Bt709,
    Unspecified,
    Reserved,
    Bt470M,
    Bt470Bg,
    Smpte170M,
    Smpte240M,
    Film,
    Bt2020,
    Smpte428,
    Smpte431,
    Smpte432,
    Ebu3213,
    #[cfg(ffmpeg_8_1)]
    Vgamut,
    #[doc(hidden)]
    Nb,
    #[cfg(ffmpeg_8_1)]
    #[doc(hidden)]
    ExtNb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorTransfer {
    Reserved0,
    Bt709,
    Unspecified,
    Reserved,
    Gamma22,
    Gamma28,
    Smpte170M,
    Smpte240M,
    Linear,
    Log,
    LogSqrt,
    Iec61966_2_4,
    Bt1361Ecg,
    Iec61966_2_1,
    Bt2020_10,
    Bt2020_12,
    Smpte2084,
    Smpte428,
    AribStdB67,
    #[cfg(ffmpeg_8_1)]
    VLog,
    #[doc(hidden)]
    Nb,
    #[cfg(ffmpeg_8_1)]
    #[doc(hidden)]
    ExtNb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorSpace {
    Rgb,
    Bt709,
    Unspecified,
    Reserved,
    Fcc,
    Bt470Bg,
    Smpte170M,
    Smpte240M,
    Ycgco,
    Bt2020Ncl,
    Bt2020Cl,
    Smpte2085,
    ChromaDerivedNcl,
    ChromaDerivedCl,
    Ictcp,
    #[cfg(ffmpeg_7_1)]
    IptC2,
    #[cfg(ffmpeg_7_1)]
    YcgcoRe,
    #[cfg(ffmpeg_7_1)]
    YcgcoRo,
    #[doc(hidden)]
    Nb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorRange {
    Unspecified,
    Mpeg,
    Jpeg,
    #[doc(hidden)]
    Nb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChromaLocation {
    Unspecified,
    Left,
    Center,
    TopLeft,
    Top,
    BottomLeft,
    Bottom,
    #[doc(hidden)]
    Nb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldOrder {
    Unknown,
    Progressive,
    Tt,
    Bb,
    Tb,
    Bt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PictureType {
    None,
    I,
    P,
    B,
    S,
    Si,
    Sp,
    Bi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlphaMode {
    Unspecified,
    Premultiplied,
    Straight,
    #[doc(hidden)]
    Nb,
}

impl From<AVColorPrimaries> for ColorPrimaries {
    fn from(primaries: AVColorPrimaries) -> Self {
        match primaries {
            AVColorPrimaries::AVCOL_PRI_RESERVED0 => Self::Reserved0,
            AVColorPrimaries::AVCOL_PRI_BT709 => Self::Bt709,
            AVColorPrimaries::AVCOL_PRI_UNSPECIFIED => Self::Unspecified,
            AVColorPrimaries::AVCOL_PRI_RESERVED => Self::Reserved,
            AVColorPrimaries::AVCOL_PRI_BT470M => Self::Bt470M,
            AVColorPrimaries::AVCOL_PRI_BT470BG => Self::Bt470Bg,
            AVColorPrimaries::AVCOL_PRI_SMPTE170M => Self::Smpte170M,
            AVColorPrimaries::AVCOL_PRI_SMPTE240M => Self::Smpte240M,
            AVColorPrimaries::AVCOL_PRI_FILM => Self::Film,
            AVColorPrimaries::AVCOL_PRI_BT2020 => Self::Bt2020,
            AVColorPrimaries::AVCOL_PRI_SMPTE428 => Self::Smpte428,
            AVColorPrimaries::AVCOL_PRI_SMPTE431 => Self::Smpte431,
            AVColorPrimaries::AVCOL_PRI_SMPTE432 => Self::Smpte432,
            AVColorPrimaries::AVCOL_PRI_EBU3213 => Self::Ebu3213,
            #[cfg(ffmpeg_8_1)]
            AVColorPrimaries::AVCOL_PRI_EXT_BASE => Self::Vgamut,
            AVColorPrimaries::AVCOL_PRI_NB => Self::Nb,
            #[cfg(ffmpeg_8_1)]
            AVColorPrimaries::AVCOL_PRI_EXT_NB => Self::ExtNb,
        }
    }
}

impl From<ColorPrimaries> for AVColorPrimaries {
    fn from(primaries: ColorPrimaries) -> Self {
        match primaries {
            ColorPrimaries::Reserved0 => AVColorPrimaries::AVCOL_PRI_RESERVED0,
            ColorPrimaries::Bt709 => AVColorPrimaries::AVCOL_PRI_BT709,
            ColorPrimaries::Unspecified => AVColorPrimaries::AVCOL_PRI_UNSPECIFIED,
            ColorPrimaries::Reserved => AVColorPrimaries::AVCOL_PRI_RESERVED,
            ColorPrimaries::Bt470M => AVColorPrimaries::AVCOL_PRI_BT470M,
            ColorPrimaries::Bt470Bg => AVColorPrimaries::AVCOL_PRI_BT470BG,
            ColorPrimaries::Smpte170M => AVColorPrimaries::AVCOL_PRI_SMPTE170M,
            ColorPrimaries::Smpte240M => AVColorPrimaries::AVCOL_PRI_SMPTE240M,
            ColorPrimaries::Film => AVColorPrimaries::AVCOL_PRI_FILM,
            ColorPrimaries::Bt2020 => AVColorPrimaries::AVCOL_PRI_BT2020,
            ColorPrimaries::Smpte428 => AVColorPrimaries::AVCOL_PRI_SMPTE428,
            ColorPrimaries::Smpte431 => AVColorPrimaries::AVCOL_PRI_SMPTE431,
            ColorPrimaries::Smpte432 => AVColorPrimaries::AVCOL_PRI_SMPTE432,
            ColorPrimaries::Ebu3213 => AVColorPrimaries::AVCOL_PRI_EBU3213,
            #[cfg(ffmpeg_8_1)]
            ColorPrimaries::Vgamut => AVColorPrimaries::AVCOL_PRI_EXT_BASE,
            ColorPrimaries::Nb => AVColorPrimaries::AVCOL_PRI_NB,
            #[cfg(ffmpeg_8_1)]
            ColorPrimaries::ExtNb => AVColorPrimaries::AVCOL_PRI_EXT_NB,
        }
    }
}

impl ColorPrimaries {
    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let value = unsafe { av_color_primaries_from_name(name.as_ptr()) };
        if value < 0 {
            None
        } else {
            Some(unsafe { std::mem::transmute::<i32, AVColorPrimaries>(value) }.into())
        }
    }

    pub fn name(self) -> Option<&'static str> {
        let ptr = unsafe { av_color_primaries_name(self.into()) };
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }.to_str().ok()
    }
}

impl fmt::Display for ColorPrimaries {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("unknown"))
    }
}

impl From<AVColorTransferCharacteristic> for ColorTransfer {
    fn from(trc: AVColorTransferCharacteristic) -> Self {
        match trc {
            AVColorTransferCharacteristic::AVCOL_TRC_RESERVED0 => Self::Reserved0,
            AVColorTransferCharacteristic::AVCOL_TRC_BT709 => Self::Bt709,
            AVColorTransferCharacteristic::AVCOL_TRC_UNSPECIFIED => Self::Unspecified,
            AVColorTransferCharacteristic::AVCOL_TRC_RESERVED => Self::Reserved,
            AVColorTransferCharacteristic::AVCOL_TRC_GAMMA22 => Self::Gamma22,
            AVColorTransferCharacteristic::AVCOL_TRC_GAMMA28 => Self::Gamma28,
            AVColorTransferCharacteristic::AVCOL_TRC_SMPTE170M => Self::Smpte170M,
            AVColorTransferCharacteristic::AVCOL_TRC_SMPTE240M => Self::Smpte240M,
            AVColorTransferCharacteristic::AVCOL_TRC_LINEAR => Self::Linear,
            AVColorTransferCharacteristic::AVCOL_TRC_LOG => Self::Log,
            AVColorTransferCharacteristic::AVCOL_TRC_LOG_SQRT => Self::LogSqrt,
            AVColorTransferCharacteristic::AVCOL_TRC_IEC61966_2_4 => Self::Iec61966_2_4,
            AVColorTransferCharacteristic::AVCOL_TRC_BT1361_ECG => Self::Bt1361Ecg,
            AVColorTransferCharacteristic::AVCOL_TRC_IEC61966_2_1 => Self::Iec61966_2_1,
            AVColorTransferCharacteristic::AVCOL_TRC_BT2020_10 => Self::Bt2020_10,
            AVColorTransferCharacteristic::AVCOL_TRC_BT2020_12 => Self::Bt2020_12,
            AVColorTransferCharacteristic::AVCOL_TRC_SMPTE2084 => Self::Smpte2084,
            AVColorTransferCharacteristic::AVCOL_TRC_SMPTE428 => Self::Smpte428,
            AVColorTransferCharacteristic::AVCOL_TRC_ARIB_STD_B67 => Self::AribStdB67,
            #[cfg(ffmpeg_8_1)]
            AVColorTransferCharacteristic::AVCOL_TRC_EXT_BASE => Self::VLog,
            AVColorTransferCharacteristic::AVCOL_TRC_NB => Self::Nb,
            #[cfg(ffmpeg_8_1)]
            AVColorTransferCharacteristic::AVCOL_TRC_EXT_NB => Self::ExtNb,
        }
    }
}

impl From<ColorTransfer> for AVColorTransferCharacteristic {
    fn from(trc: ColorTransfer) -> Self {
        match trc {
            ColorTransfer::Reserved0 => AVColorTransferCharacteristic::AVCOL_TRC_RESERVED0,
            ColorTransfer::Bt709 => AVColorTransferCharacteristic::AVCOL_TRC_BT709,
            ColorTransfer::Unspecified => AVColorTransferCharacteristic::AVCOL_TRC_UNSPECIFIED,
            ColorTransfer::Reserved => AVColorTransferCharacteristic::AVCOL_TRC_RESERVED,
            ColorTransfer::Gamma22 => AVColorTransferCharacteristic::AVCOL_TRC_GAMMA22,
            ColorTransfer::Gamma28 => AVColorTransferCharacteristic::AVCOL_TRC_GAMMA28,
            ColorTransfer::Smpte170M => AVColorTransferCharacteristic::AVCOL_TRC_SMPTE170M,
            ColorTransfer::Smpte240M => AVColorTransferCharacteristic::AVCOL_TRC_SMPTE240M,
            ColorTransfer::Linear => AVColorTransferCharacteristic::AVCOL_TRC_LINEAR,
            ColorTransfer::Log => AVColorTransferCharacteristic::AVCOL_TRC_LOG,
            ColorTransfer::LogSqrt => AVColorTransferCharacteristic::AVCOL_TRC_LOG_SQRT,
            ColorTransfer::Iec61966_2_4 => AVColorTransferCharacteristic::AVCOL_TRC_IEC61966_2_4,
            ColorTransfer::Bt1361Ecg => AVColorTransferCharacteristic::AVCOL_TRC_BT1361_ECG,
            ColorTransfer::Iec61966_2_1 => AVColorTransferCharacteristic::AVCOL_TRC_IEC61966_2_1,
            ColorTransfer::Bt2020_10 => AVColorTransferCharacteristic::AVCOL_TRC_BT2020_10,
            ColorTransfer::Bt2020_12 => AVColorTransferCharacteristic::AVCOL_TRC_BT2020_12,
            ColorTransfer::Smpte2084 => AVColorTransferCharacteristic::AVCOL_TRC_SMPTE2084,
            ColorTransfer::Smpte428 => AVColorTransferCharacteristic::AVCOL_TRC_SMPTE428,
            ColorTransfer::AribStdB67 => AVColorTransferCharacteristic::AVCOL_TRC_ARIB_STD_B67,
            #[cfg(ffmpeg_8_1)]
            ColorTransfer::VLog => AVColorTransferCharacteristic::AVCOL_TRC_EXT_BASE,
            ColorTransfer::Nb => AVColorTransferCharacteristic::AVCOL_TRC_NB,
            #[cfg(ffmpeg_8_1)]
            ColorTransfer::ExtNb => AVColorTransferCharacteristic::AVCOL_TRC_EXT_NB,
        }
    }
}

impl ColorTransfer {
    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let value = unsafe { av_color_transfer_from_name(name.as_ptr()) };
        if value < 0 {
            None
        } else {
            Some(unsafe { std::mem::transmute::<i32, AVColorTransferCharacteristic>(value) }.into())
        }
    }

    pub fn name(self) -> Option<&'static str> {
        let ptr = unsafe { av_color_transfer_name(self.into()) };
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }.to_str().ok()
    }
}

impl fmt::Display for ColorTransfer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("unknown"))
    }
}

impl From<AVColorSpace> for ColorSpace {
    fn from(space: AVColorSpace) -> Self {
        match space {
            AVColorSpace::AVCOL_SPC_RGB => Self::Rgb,
            AVColorSpace::AVCOL_SPC_BT709 => Self::Bt709,
            AVColorSpace::AVCOL_SPC_UNSPECIFIED => Self::Unspecified,
            AVColorSpace::AVCOL_SPC_RESERVED => Self::Reserved,
            AVColorSpace::AVCOL_SPC_FCC => Self::Fcc,
            AVColorSpace::AVCOL_SPC_BT470BG => Self::Bt470Bg,
            AVColorSpace::AVCOL_SPC_SMPTE170M => Self::Smpte170M,
            AVColorSpace::AVCOL_SPC_SMPTE240M => Self::Smpte240M,
            AVColorSpace::AVCOL_SPC_YCGCO => Self::Ycgco,
            AVColorSpace::AVCOL_SPC_BT2020_NCL => Self::Bt2020Ncl,
            AVColorSpace::AVCOL_SPC_BT2020_CL => Self::Bt2020Cl,
            AVColorSpace::AVCOL_SPC_SMPTE2085 => Self::Smpte2085,
            AVColorSpace::AVCOL_SPC_CHROMA_DERIVED_NCL => Self::ChromaDerivedNcl,
            AVColorSpace::AVCOL_SPC_CHROMA_DERIVED_CL => Self::ChromaDerivedCl,
            AVColorSpace::AVCOL_SPC_ICTCP => Self::Ictcp,
            #[cfg(ffmpeg_7_1)]
            AVColorSpace::AVCOL_SPC_IPT_C2 => Self::IptC2,
            #[cfg(ffmpeg_7_1)]
            AVColorSpace::AVCOL_SPC_YCGCO_RE => Self::YcgcoRe,
            #[cfg(ffmpeg_7_1)]
            AVColorSpace::AVCOL_SPC_YCGCO_RO => Self::YcgcoRo,
            AVColorSpace::AVCOL_SPC_NB => Self::Nb,
        }
    }
}

impl From<ColorSpace> for AVColorSpace {
    fn from(space: ColorSpace) -> Self {
        match space {
            ColorSpace::Rgb => AVColorSpace::AVCOL_SPC_RGB,
            ColorSpace::Bt709 => AVColorSpace::AVCOL_SPC_BT709,
            ColorSpace::Unspecified => AVColorSpace::AVCOL_SPC_UNSPECIFIED,
            ColorSpace::Reserved => AVColorSpace::AVCOL_SPC_RESERVED,
            ColorSpace::Fcc => AVColorSpace::AVCOL_SPC_FCC,
            ColorSpace::Bt470Bg => AVColorSpace::AVCOL_SPC_BT470BG,
            ColorSpace::Smpte170M => AVColorSpace::AVCOL_SPC_SMPTE170M,
            ColorSpace::Smpte240M => AVColorSpace::AVCOL_SPC_SMPTE240M,
            ColorSpace::Ycgco => AVColorSpace::AVCOL_SPC_YCGCO,
            ColorSpace::Bt2020Ncl => AVColorSpace::AVCOL_SPC_BT2020_NCL,
            ColorSpace::Bt2020Cl => AVColorSpace::AVCOL_SPC_BT2020_CL,
            ColorSpace::Smpte2085 => AVColorSpace::AVCOL_SPC_SMPTE2085,
            ColorSpace::ChromaDerivedNcl => AVColorSpace::AVCOL_SPC_CHROMA_DERIVED_NCL,
            ColorSpace::ChromaDerivedCl => AVColorSpace::AVCOL_SPC_CHROMA_DERIVED_CL,
            ColorSpace::Ictcp => AVColorSpace::AVCOL_SPC_ICTCP,
            #[cfg(ffmpeg_7_1)]
            ColorSpace::IptC2 => AVColorSpace::AVCOL_SPC_IPT_C2,
            #[cfg(ffmpeg_7_1)]
            ColorSpace::YcgcoRe => AVColorSpace::AVCOL_SPC_YCGCO_RE,
            #[cfg(ffmpeg_7_1)]
            ColorSpace::YcgcoRo => AVColorSpace::AVCOL_SPC_YCGCO_RO,
            ColorSpace::Nb => AVColorSpace::AVCOL_SPC_NB,
        }
    }
}

impl ColorSpace {
    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let value = unsafe { av_color_space_from_name(name.as_ptr()) };
        if value < 0 {
            None
        } else {
            Some(unsafe { std::mem::transmute::<i32, AVColorSpace>(value) }.into())
        }
    }

    pub fn name(self) -> Option<&'static str> {
        let ptr = unsafe { av_color_space_name(self.into()) };
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }.to_str().ok()
    }
}

impl fmt::Display for ColorSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("unknown"))
    }
}

impl From<AVColorRange> for ColorRange {
    fn from(range: AVColorRange) -> Self {
        match range {
            AVColorRange::AVCOL_RANGE_UNSPECIFIED => Self::Unspecified,
            AVColorRange::AVCOL_RANGE_MPEG => Self::Mpeg,
            AVColorRange::AVCOL_RANGE_JPEG => Self::Jpeg,
            AVColorRange::AVCOL_RANGE_NB => Self::Nb,
        }
    }
}

impl From<ColorRange> for AVColorRange {
    fn from(range: ColorRange) -> Self {
        match range {
            ColorRange::Unspecified => AVColorRange::AVCOL_RANGE_UNSPECIFIED,
            ColorRange::Mpeg => AVColorRange::AVCOL_RANGE_MPEG,
            ColorRange::Jpeg => AVColorRange::AVCOL_RANGE_JPEG,
            ColorRange::Nb => AVColorRange::AVCOL_RANGE_NB,
        }
    }
}

impl ColorRange {
    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let value = unsafe { av_color_range_from_name(name.as_ptr()) };
        if value < 0 {
            None
        } else {
            Some(unsafe { std::mem::transmute::<i32, AVColorRange>(value) }.into())
        }
    }

    pub fn name(self) -> Option<&'static str> {
        let ptr = unsafe { av_color_range_name(self.into()) };
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }.to_str().ok()
    }
}

impl fmt::Display for ColorRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("unknown"))
    }
}

impl From<AVChromaLocation> for ChromaLocation {
    fn from(location: AVChromaLocation) -> Self {
        match location {
            AVChromaLocation::AVCHROMA_LOC_UNSPECIFIED => Self::Unspecified,
            AVChromaLocation::AVCHROMA_LOC_LEFT => Self::Left,
            AVChromaLocation::AVCHROMA_LOC_CENTER => Self::Center,
            AVChromaLocation::AVCHROMA_LOC_TOPLEFT => Self::TopLeft,
            AVChromaLocation::AVCHROMA_LOC_TOP => Self::Top,
            AVChromaLocation::AVCHROMA_LOC_BOTTOMLEFT => Self::BottomLeft,
            AVChromaLocation::AVCHROMA_LOC_BOTTOM => Self::Bottom,
            AVChromaLocation::AVCHROMA_LOC_NB => Self::Nb,
        }
    }
}

impl From<ChromaLocation> for AVChromaLocation {
    fn from(location: ChromaLocation) -> Self {
        match location {
            ChromaLocation::Unspecified => AVChromaLocation::AVCHROMA_LOC_UNSPECIFIED,
            ChromaLocation::Left => AVChromaLocation::AVCHROMA_LOC_LEFT,
            ChromaLocation::Center => AVChromaLocation::AVCHROMA_LOC_CENTER,
            ChromaLocation::TopLeft => AVChromaLocation::AVCHROMA_LOC_TOPLEFT,
            ChromaLocation::Top => AVChromaLocation::AVCHROMA_LOC_TOP,
            ChromaLocation::BottomLeft => AVChromaLocation::AVCHROMA_LOC_BOTTOMLEFT,
            ChromaLocation::Bottom => AVChromaLocation::AVCHROMA_LOC_BOTTOM,
            ChromaLocation::Nb => AVChromaLocation::AVCHROMA_LOC_NB,
        }
    }
}

impl ChromaLocation {
    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let value = unsafe { av_chroma_location_from_name(name.as_ptr()) };
        if value < 0 {
            None
        } else {
            Some(unsafe { std::mem::transmute::<i32, AVChromaLocation>(value) }.into())
        }
    }

    pub fn name(self) -> Option<&'static str> {
        let ptr = unsafe { av_chroma_location_name(self.into()) };
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }.to_str().ok()
    }
}

impl fmt::Display for ChromaLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name().unwrap_or("unknown"))
    }
}

impl From<AVFieldOrder> for FieldOrder {
    fn from(order: AVFieldOrder) -> Self {
        match order {
            AVFieldOrder::AV_FIELD_UNKNOWN => Self::Unknown,
            AVFieldOrder::AV_FIELD_PROGRESSIVE => Self::Progressive,
            AVFieldOrder::AV_FIELD_TT => Self::Tt,
            AVFieldOrder::AV_FIELD_BB => Self::Bb,
            AVFieldOrder::AV_FIELD_TB => Self::Tb,
            AVFieldOrder::AV_FIELD_BT => Self::Bt,
        }
    }
}

impl From<FieldOrder> for AVFieldOrder {
    fn from(order: FieldOrder) -> Self {
        match order {
            FieldOrder::Unknown => AVFieldOrder::AV_FIELD_UNKNOWN,
            FieldOrder::Progressive => AVFieldOrder::AV_FIELD_PROGRESSIVE,
            FieldOrder::Tt => AVFieldOrder::AV_FIELD_TT,
            FieldOrder::Bb => AVFieldOrder::AV_FIELD_BB,
            FieldOrder::Tb => AVFieldOrder::AV_FIELD_TB,
            FieldOrder::Bt => AVFieldOrder::AV_FIELD_BT,
        }
    }
}

impl From<AVPictureType> for PictureType {
    fn from(picture_type: AVPictureType) -> Self {
        match picture_type {
            AVPictureType::AV_PICTURE_TYPE_NONE => Self::None,
            AVPictureType::AV_PICTURE_TYPE_I => Self::I,
            AVPictureType::AV_PICTURE_TYPE_P => Self::P,
            AVPictureType::AV_PICTURE_TYPE_B => Self::B,
            AVPictureType::AV_PICTURE_TYPE_S => Self::S,
            AVPictureType::AV_PICTURE_TYPE_SI => Self::Si,
            AVPictureType::AV_PICTURE_TYPE_SP => Self::Sp,
            AVPictureType::AV_PICTURE_TYPE_BI => Self::Bi,
        }
    }
}

impl From<PictureType> for AVPictureType {
    fn from(picture_type: PictureType) -> Self {
        match picture_type {
            PictureType::None => AVPictureType::AV_PICTURE_TYPE_NONE,
            PictureType::I => AVPictureType::AV_PICTURE_TYPE_I,
            PictureType::P => AVPictureType::AV_PICTURE_TYPE_P,
            PictureType::B => AVPictureType::AV_PICTURE_TYPE_B,
            PictureType::S => AVPictureType::AV_PICTURE_TYPE_S,
            PictureType::Si => AVPictureType::AV_PICTURE_TYPE_SI,
            PictureType::Sp => AVPictureType::AV_PICTURE_TYPE_SP,
            PictureType::Bi => AVPictureType::AV_PICTURE_TYPE_BI,
        }
    }
}

#[cfg(ffmpeg_8_1)]

impl From<AVAlphaMode> for AlphaMode {
    #[cfg(ffmpeg_8_1)]
    fn from(mode: AVAlphaMode) -> Self {
        match mode {
            AVAlphaMode::AVALPHA_MODE_UNSPECIFIED => Self::Unspecified,
            AVAlphaMode::AVALPHA_MODE_PREMULTIPLIED => Self::Premultiplied,
            AVAlphaMode::AVALPHA_MODE_STRAIGHT => Self::Straight,
            AVAlphaMode::AVALPHA_MODE_NB => Self::Nb,
        }
    }
}

#[cfg(ffmpeg_8_1)]
impl From<AlphaMode> for AVAlphaMode {
    fn from(mode: AlphaMode) -> Self {
        match mode {
            AlphaMode::Unspecified => AVAlphaMode::AVALPHA_MODE_UNSPECIFIED,
            AlphaMode::Premultiplied => AVAlphaMode::AVALPHA_MODE_PREMULTIPLIED,
            AlphaMode::Straight => AVAlphaMode::AVALPHA_MODE_STRAIGHT,
            AlphaMode::Nb => AVAlphaMode::AVALPHA_MODE_NB,
        }
    }
}

#[cfg(ffmpeg_8_1)]
impl AlphaMode {
    pub fn find_by_name(name: &str) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let value = unsafe { av_alpha_mode_from_name(name.as_ptr()) };
        if (value as i32) < 0 {
            None
        } else {
            Some(value.into())
        }
    }

    pub fn name(self) -> Option<&'static str> {
        let ptr = unsafe { av_alpha_mode_name(self.into()) };
        if ptr.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(ptr) }.to_str().ok()
    }
}
