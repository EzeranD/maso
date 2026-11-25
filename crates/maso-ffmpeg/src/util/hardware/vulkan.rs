// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{c_int, c_void},
    marker::PhantomData,
    ptr::NonNull,
    slice,
};

use ash::vk::{self, Handle};
use bitflags::bitflags;
#[cfg(ffmpeg_7_1)]
use ffmsys::AVVulkanDeviceQueueFamily;
use ffmsys::{
    AVHWFramesContext, AVVkFrame, AVVkFrameFlags, AVVulkanDeviceContext, AVVulkanFramesContext,
};

use crate::util::{
    frame::{Error, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame, video_private},
    hardware::{FramesContext, Initialized, frames::Uninitialized},
    pixel::PixelFormat,
};

pub struct Vulkan;

pub struct Device<'a> {
    ptr: NonNull<AVVulkanDeviceContext>,
    _owner: PhantomData<&'a ()>,
}

pub struct Frames<'a, State = Initialized> {
    ptr: NonNull<AVVulkanFramesContext>,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

#[derive(Clone, Copy)]
pub struct Data<'a> {
    frame: &'a Frame<Video>,
    ptr: NonNull<AVVkFrame>,
}

pub struct LockedData<'a> {
    ptr: NonNull<AVVkFrame>,
    frames_ctx: NonNull<AVHWFramesContext>,
    len: usize,
    unlock: Option<unsafe extern "C" fn(*mut AVHWFramesContext, *mut AVVkFrame)>,
    _frame: PhantomData<&'a Frame<Video>>,
}

#[cfg(ffmpeg_7_1)]
#[repr(transparent)]
pub struct QueueFamily(AVVulkanDeviceQueueFamily);

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct FrameFlags: u32 {
        const NONE = AVVkFrameFlags::AV_VK_FRAME_FLAG_NONE as u32;
        const DISABLE_MULTIPLANE = AVVkFrameFlags::AV_VK_FRAME_FLAG_DISABLE_MULTIPLANE as u32;
    }
}

#[cfg(not(ffmpeg_9_0))]
pub type AccessFlags = vk::AccessFlags;
#[cfg(ffmpeg_9_0)]
pub type AccessFlags = vk::AccessFlags2;

#[cfg(not(ffmpeg_7_1))]
fn enabled_queue_family(index: c_int, count: c_int) -> Option<(u32, u32)> {
    let index = index.try_into().ok()?;
    let count = count.try_into().ok()?;
    (count != 0).then_some((index, count))
}

impl<'a> VideoDataKind<'a> for Vulkan {
    type Output = Data<'a>;

    fn get(data: VideoData<'a>) -> Option<Self::Output> {
        if let VideoData::Vulkan(vulkan) = data {
            Some(vulkan)
        } else {
            None
        }
    }
}

impl super::private::Sealed for Vulkan {}
impl video_private::Sealed for Vulkan {}

impl Device<'_> {
    pub fn instance(&self) -> vk::Instance {
        let inst = unsafe { self.ptr.as_ref().inst };
        vk::Instance::from_raw(inst as u64)
    }

    pub fn physical_device(&self) -> vk::PhysicalDevice {
        let phys_dev = unsafe { self.ptr.as_ref().phys_dev };
        vk::PhysicalDevice::from_raw(phys_dev as u64)
    }

    pub fn device(&self) -> vk::Device {
        let act_dev = unsafe { self.ptr.as_ref().act_dev };
        vk::Device::from_raw(act_dev as u64)
    }

    #[cfg(ffmpeg_7_1)]
    pub fn queue_families(&self) -> &[QueueFamily] {
        let qf = unsafe { &self.ptr.as_ref().qf };
        let nb_qf = unsafe { self.ptr.as_ref().nb_qf };
        let len = (nb_qf.max(0) as usize).min(qf.len());
        unsafe { slice::from_raw_parts(qf.as_ptr().cast(), len) }
    }

    #[cfg(ffmpeg_9_0)]
    pub fn queue_flags(&self) -> vk::DeviceQueueCreateFlags {
        let flags = unsafe { self.ptr.as_ref().queue_flags };
        vk::DeviceQueueCreateFlags::from_raw(flags)
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn graphics_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_index, dev.nb_graphics_queues)
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn transfer_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_tx_index, dev.nb_tx_queues)
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn compute_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_comp_index, dev.nb_comp_queues)
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn encode_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_encode_index, dev.nb_encode_queues)
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn decode_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_decode_index, dev.nb_decode_queues)
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>) -> Self {
        Self {
            ptr: ptr.cast(),
            _owner: PhantomData,
        }
    }
}

impl<State> Frames<'_, State> {
    pub fn tiling(&self) -> vk::ImageTiling {
        let tiling = unsafe { self.ptr.as_ref().tiling };
        vk::ImageTiling::from_raw(tiling)
    }

    pub fn usage(&self) -> vk::ImageUsageFlags {
        let usage = unsafe { self.ptr.as_ref().usage };
        vk::ImageUsageFlags::from_raw(usage as u32)
    }

    pub fn flags(&self) -> FrameFlags {
        let flags = unsafe { (&raw const self.ptr.as_ref().flags).cast::<u32>().read() };
        FrameFlags::from_bits_retain(flags)
    }

    pub fn img_flags(&self) -> vk::ImageCreateFlags {
        let img_flags = unsafe { self.ptr.as_ref().img_flags };
        vk::ImageCreateFlags::from_raw(img_flags)
    }

    pub fn formats(&self) -> &[vk::Format] {
        let formats = unsafe { &self.ptr.as_ref().format };
        let len = formats
            .iter()
            .take_while(|&&format| format != vk::Format::UNDEFINED.as_raw())
            .count();
        unsafe { slice::from_raw_parts(formats.as_ptr().cast(), len) }
    }

    pub fn layer_count(&self) -> u32 {
        unsafe { self.ptr.as_ref().nb_layers.max(0) as u32 }
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>) -> Self {
        Self {
            ptr: ptr.cast(),
            _owner: PhantomData,
            _state: PhantomData,
        }
    }
}

impl Frames<'_, Uninitialized> {
    pub fn set_tiling(&mut self, tiling: vk::ImageTiling) {
        unsafe { self.ptr.as_mut().tiling = tiling.as_raw() };
    }

    pub fn set_usage(&mut self, usage: vk::ImageUsageFlags) {
        unsafe { self.ptr.as_mut().usage = usage.as_raw() as _ };
    }

    pub fn set_flags(&mut self, flags: FrameFlags) {
        unsafe {
            (&raw mut self.ptr.as_mut().flags)
                .cast::<u32>()
                .write(flags.bits());
        }
    }

    pub fn set_img_flags(&mut self, flags: vk::ImageCreateFlags) {
        unsafe { self.ptr.as_mut().img_flags = flags.as_raw() };
    }

    pub fn set_formats(&mut self, formats: &[vk::Format]) {
        let dst = unsafe { &mut self.ptr.as_mut().format };
        dst.fill(vk::Format::UNDEFINED.as_raw());
        for (slot, &format) in dst.iter_mut().zip(formats) {
            *slot = format.as_raw();
        }
    }

    pub fn set_layer_count(&mut self, count: u32) {
        unsafe { self.ptr.as_mut().nb_layers = count.min(c_int::MAX as u32) as c_int };
    }
}

impl<'a> Data<'a> {
    pub(crate) fn new(frame: &'a Frame<Video>) -> Option<Self> {
        let ptr = NonNull::new(unsafe { (*frame.as_ptr()).data[0] })?.cast();
        Some(Self { frame, ptr })
    }

    pub fn frames_ctx(&self) -> Option<FramesContext<Initialized>> {
        unsafe { FramesContext::ref_from_ptr((*self.frame.as_ptr()).hw_frames_ctx) }
    }

    pub fn sw_format(&self) -> Option<PixelFormat> {
        Some(self.frames_ctx()?.sw_format())
    }

    pub fn map(&self, format: Option<PixelFormat>, flags: MapFlags) -> Result<Frame<Video>, Error> {
        map_frame(self.frame, format, flags)
    }

    pub fn images(&self) -> &'a [vk::Image] {
        let images = unsafe { &self.ptr.as_ref().img };
        let len = images
            .iter()
            .take_while(|&&image| image != vk::Image::null().as_raw())
            .count();
        unsafe { slice::from_raw_parts(images.as_ptr().cast(), len) }
    }

    pub fn tiling(&self) -> vk::ImageTiling {
        let tiling = unsafe { self.ptr.as_ref().tiling };
        vk::ImageTiling::from_raw(tiling)
    }

    pub fn memory(&self) -> &'a [vk::DeviceMemory] {
        let mem = unsafe { &self.ptr.as_ref().mem };
        let len = mem
            .iter()
            .take_while(|&&raw| raw != vk::DeviceMemory::null().as_raw())
            .count();
        unsafe { slice::from_raw_parts(mem.as_ptr().cast(), len) }
    }

    pub fn sizes(&self) -> &'a [usize] {
        let mem = unsafe { &self.ptr.as_ref().mem };
        let len = mem
            .iter()
            .take_while(|&&raw| raw != vk::DeviceMemory::null().as_raw())
            .count();
        unsafe { &self.ptr.as_ref().size[..len] }
    }

    pub fn flags(&self) -> vk::MemoryPropertyFlags {
        let flags = unsafe { self.ptr.as_ref().flags };
        vk::MemoryPropertyFlags::from_raw(flags as u32)
    }

    pub fn semaphores(&self) -> &'a [vk::Semaphore] {
        let len = self.images().len();
        let semaphores = unsafe { &self.ptr.as_ref().sem };
        unsafe { slice::from_raw_parts(semaphores.as_ptr().cast(), len) }
    }

    pub fn offsets(&self) -> &'a [isize] {
        let len = self.images().len();
        unsafe { &self.ptr.as_ref().offset[..len] }
    }

    pub fn lock(&self) -> Option<LockedData<'a>> {
        let frames_ctx = self.frames_ctx()?;
        let frames_ctx_ptr =
            NonNull::new(unsafe { (*(*self.frame.as_ptr()).hw_frames_ctx).data.cast() })?;
        let ptr = self.ptr;
        let len = self.images().len();
        let (lock, unlock) = {
            let hwctx = frames_ctx.hwctx().get::<Vulkan>()?;
            let raw = unsafe { hwctx.ptr.as_ref() };
            (raw.lock_frame, raw.unlock_frame)
        };

        if let Some(lock) = lock {
            unsafe { lock(frames_ctx_ptr.as_ptr(), ptr.as_ptr()) };
        }

        Some(LockedData {
            frames_ctx: frames_ctx_ptr,
            ptr,
            len,
            unlock,
            _frame: PhantomData,
        })
    }
}

impl LockedData<'_> {
    pub fn images(&self) -> &[vk::Image] {
        let images = unsafe { &self.ptr.as_ref().img };
        unsafe { slice::from_raw_parts(images.as_ptr().cast(), self.len) }
    }

    pub fn access(&self) -> &[AccessFlags] {
        let access = unsafe { &self.ptr.as_ref().access };
        unsafe { slice::from_raw_parts(access.as_ptr().cast(), self.len) }
    }

    pub fn access_mut(&mut self) -> &mut [AccessFlags] {
        let access = unsafe { &mut self.ptr.as_mut().access };
        unsafe { slice::from_raw_parts_mut(access.as_mut_ptr().cast(), self.len) }
    }

    pub fn layouts(&self) -> &[vk::ImageLayout] {
        let layouts = unsafe { &self.ptr.as_ref().layout };
        unsafe { slice::from_raw_parts(layouts.as_ptr().cast(), self.len) }
    }

    pub fn layouts_mut(&mut self) -> &mut [vk::ImageLayout] {
        let layouts = unsafe { &mut self.ptr.as_mut().layout };
        unsafe { slice::from_raw_parts_mut(layouts.as_mut_ptr().cast(), self.len) }
    }

    pub fn semaphores(&self) -> &[vk::Semaphore] {
        let semaphores = unsafe { &self.ptr.as_ref().sem };
        unsafe { slice::from_raw_parts(semaphores.as_ptr().cast(), self.len) }
    }

    pub fn sem_values(&self) -> &[u64] {
        unsafe { &self.ptr.as_ref().sem_value[..self.len] }
    }

    pub fn sem_values_mut(&mut self) -> &mut [u64] {
        unsafe { &mut self.ptr.as_mut().sem_value[..self.len] }
    }

    pub fn queue_families(&self) -> &[u32] {
        unsafe { &self.ptr.as_ref().queue_family[..self.len] }
    }

    pub fn queue_families_mut(&mut self) -> &mut [u32] {
        unsafe { &mut self.ptr.as_mut().queue_family[..self.len] }
    }
}

impl Drop for LockedData<'_> {
    fn drop(&mut self) {
        if let Some(unlock) = self.unlock {
            unsafe { unlock(self.frames_ctx.as_ptr(), self.ptr.as_ptr()) };
        }
    }
}

#[cfg(ffmpeg_7_1)]
impl QueueFamily {
    pub fn index(&self) -> u32 {
        self.0.idx.max(0) as u32
    }

    pub fn count(&self) -> u32 {
        self.0.num.max(0) as u32
    }

    pub fn flags(&self) -> vk::QueueFlags {
        vk::QueueFlags::from_raw(self.0.flags)
    }

    pub fn video_capabilities(&self) -> vk::VideoCodecOperationFlagsKHR {
        vk::VideoCodecOperationFlagsKHR::from_raw(self.0.video_caps as u32)
    }
}
