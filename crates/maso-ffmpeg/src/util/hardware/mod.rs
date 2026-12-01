// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#[cfg(all(target_os = "windows", feature = "d3d11"))]
pub mod d3d11;
#[cfg(all(target_os = "windows", feature = "d3d12", ffmpeg_7_0))]
pub mod d3d12;
pub mod device;
#[cfg(unix)]
pub mod drm;
pub mod frames;
pub mod vaapi;
#[cfg(all(target_vendor = "apple", feature = "videotoolbox"))]
pub mod videotoolbox;
#[cfg(feature = "vulkan")]
pub mod vulkan;

pub use device::DeviceContext;
pub use frames::FramesContext;

pub struct Uninitialized;

#[derive(Clone)]
pub struct Initialized;

mod private {
    pub trait Sealed {}
}
