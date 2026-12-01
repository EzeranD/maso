// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::{
    ffi::{CString, NulError, c_char, c_int, c_void},
    marker::PhantomData,
    ptr::{self, NonNull},
    slice,
};

use ash::vk::{self, Handle};
#[cfg(ffmpeg_5_0)]
use bitflags::bitflags;
#[cfg(ffmpeg_6_1)]
use ffmsys::AVHWFramesContext;
#[cfg(ffmpeg_5_0)]
use ffmsys::AVVkFrameFlags;
#[cfg(ffmpeg_7_1)]
use ffmsys::AVVulkanDeviceQueueFamily;
use ffmsys::{AVHWDeviceContext, AVVkFrame, AVVulkanDeviceContext, AVVulkanFramesContext};
use snafu::{ResultExt, Snafu};

use crate::util::{
    frame::{
        Error as FrameError, Frame, MapFlags, Video, VideoData, VideoDataKind, map_frame,
        video_private,
    },
    hardware::{FramesContext, Initialized, Uninitialized},
    pixel::PixelFormat,
};

#[derive(Debug, Snafu)]
pub enum Error {
    #[snafu(display("extension name contains a null byte"))]
    InvalidExtensionName { source: NulError },
    #[snafu(display("device has no extension storage"))]
    MissingExtensionStorage,
    #[snafu(display("too many extensions"))]
    TooManyExtensions,
    #[cfg(not(ffmpeg_7_1))]
    #[snafu(display("queue family index or count is too large"))]
    QueueFamilyOverflow,
}

pub struct Vulkan;

pub struct Device<'a, State = Initialized> {
    ptr: NonNull<AVVulkanDeviceContext>,
    extensions: *mut Extensions,
    _owner: PhantomData<&'a ()>,
    _state: PhantomData<State>,
}

pub(super) struct Extensions {
    pub inst_names: Vec<CString>,
    pub inst_ptrs: Box<[*const c_char]>,
    pub dev_names: Vec<CString>,
    pub dev_ptrs: Box<[*const c_char]>,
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

#[cfg(ffmpeg_6_1)]
pub struct LockedData<'a> {
    ptr: NonNull<AVVkFrame>,
    frames_ctx: NonNull<AVHWFramesContext>,
    len: usize,
    unlock: unsafe extern "C" fn(*mut AVHWFramesContext, *mut AVVkFrame),
    _frame: PhantomData<&'a Frame<Video>>,
}

#[cfg(ffmpeg_7_1)]
#[repr(transparent)]
pub struct QueueFamily(AVVulkanDeviceQueueFamily);

#[cfg(ffmpeg_5_0)]
bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct FrameFlags: u32 {
        const NONE = AVVkFrameFlags::AV_VK_FRAME_FLAG_NONE as u32;
        #[cfg(not(ffmpeg_8_0))]
        const CONTIGUOUS_MEMORY = AVVkFrameFlags::AV_VK_FRAME_FLAG_CONTIGUOUS_MEMORY as u32;
        #[cfg(ffmpeg_6_1)]
        const DISABLE_MULTIPLANE = AVVkFrameFlags::AV_VK_FRAME_FLAG_DISABLE_MULTIPLANE as u32;
    }
}

#[cfg(not(ffmpeg_9_0))]
pub type AccessFlags = vk::AccessFlags;
#[cfg(ffmpeg_9_0)]
pub type AccessFlags = vk::AccessFlags2;

pub(super) unsafe fn prepare(device: &mut AVHWDeviceContext) {
    #[cfg(not(ffmpeg_5_0))]
    {
        let hwctx = unsafe { &mut *device.hwctx.cast::<AVVulkanDeviceContext>() };
        hwctx.queue_family_comp_index = -1;
        hwctx.queue_family_tx_index = -1;
    }
    device.user_opaque = Box::into_raw(Box::new(Extensions::new())).cast();
    device.free = Some(free_device);
}

unsafe extern "C" fn free_device(device: *mut AVHWDeviceContext) {
    unsafe {
        if !(*device).user_opaque.is_null() {
            drop(Box::from_raw((*device).user_opaque.cast::<Extensions>()));
        }
    }
}

#[cfg(not(ffmpeg_7_1))]
fn enabled_queue_family(index: c_int, count: c_int) -> Option<(u32, u32)> {
    let index = index.try_into().ok()?;
    let count = count.try_into().ok()?;
    (count != 0).then_some((index, count))
}

#[cfg(not(ffmpeg_7_1))]
fn queue_family(value: Option<(u32, u32)>) -> Result<(c_int, c_int), Error> {
    let Some((index, count)) = value else {
        return Ok((-1, 0));
    };

    let index = index.try_into().map_err(|_| Error::QueueFamilyOverflow)?;
    let count = count.try_into().map_err(|_| Error::QueueFamilyOverflow)?;
    Ok((index, count))
}

#[cfg(all(ffmpeg_7_1, not(ffmpeg_9_0)))]
fn set_legacy_queue_families(hwctx: &mut AVVulkanDeviceContext, families: &[QueueFamily]) {
    use vk::QueueFlags as Flags;

    let first = |flags| {
        families
            .iter()
            .find(|family| family.flags().contains(flags))
            .map_or((-1, 0), |family| (family.0.idx, family.0.num))
    };

    (hwctx.queue_family_index, hwctx.nb_graphics_queues) = first(Flags::GRAPHICS);
    (hwctx.queue_family_tx_index, hwctx.nb_tx_queues) = first(Flags::TRANSFER);
    (hwctx.queue_family_comp_index, hwctx.nb_comp_queues) = first(Flags::COMPUTE);
    (hwctx.queue_family_encode_index, hwctx.nb_encode_queues) = first(Flags::VIDEO_ENCODE_KHR);
    (hwctx.queue_family_decode_index, hwctx.nb_decode_queues) = first(Flags::VIDEO_DECODE_KHR);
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

impl<State> Device<'_, State> {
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
        let hwctx = unsafe { self.ptr.as_ref() };
        let len = (hwctx.nb_qf.max(0) as usize).min(hwctx.qf.len());
        unsafe { slice::from_raw_parts(hwctx.qf.as_ptr().cast(), len) }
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

    #[cfg(all(not(ffmpeg_7_1), ffmpeg_5_0))]
    pub fn encode_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_encode_index, dev.nb_encode_queues)
    }

    #[cfg(all(not(ffmpeg_7_1), ffmpeg_5_0))]
    pub fn decode_queue_family(&self) -> Option<(u32, u32)> {
        let dev = unsafe { self.ptr.as_ref() };
        enabled_queue_family(dev.queue_family_decode_index, dev.nb_decode_queues)
    }

    pub(super) unsafe fn from_raw(ptr: NonNull<c_void>, extensions: *mut Extensions) -> Self {
        Self {
            ptr: ptr.cast(),
            extensions,
            _owner: PhantomData,
            _state: PhantomData,
        }
    }
}

impl Device<'_, Uninitialized> {
    #[cfg(ffmpeg_5_0)]
    pub unsafe fn set_get_proc_addr(&mut self, get_proc_addr: vk::PFN_vkGetInstanceProcAddr) {
        let get_proc_addr = unsafe {
            std::mem::transmute::<vk::PFN_vkGetInstanceProcAddr, ffmsys::PFN_vkGetInstanceProcAddr>(
                get_proc_addr,
            )
        };
        unsafe { self.ptr.as_mut().get_proc_addr = get_proc_addr };
    }

    pub unsafe fn set_instance(&mut self, instance: vk::Instance) {
        unsafe { self.ptr.as_mut().inst = instance.as_raw() as _ };
    }

    pub unsafe fn set_physical_device(&mut self, device: vk::PhysicalDevice) {
        unsafe { self.ptr.as_mut().phys_dev = device.as_raw() as _ };
    }

    pub unsafe fn set_device(&mut self, device: vk::Device) {
        unsafe { self.ptr.as_mut().act_dev = device.as_raw() as _ };
    }

    pub fn set_enabled_instance_extensions(&mut self, extensions: &[&str]) -> Result<(), Error> {
        if self.extensions.is_null() {
            return MissingExtensionStorageSnafu.fail();
        }
        if extensions.len() > c_int::MAX as usize {
            return TooManyExtensionsSnafu.fail();
        }

        let owned = extensions
            .iter()
            .map(|extension| CString::new(*extension).context(InvalidExtensionNameSnafu))
            .collect::<Result<Vec<_>, _>>()?;

        let storage = unsafe { &mut *self.extensions };
        let hwctx = unsafe { self.ptr.as_mut() };

        if owned.is_empty() {
            storage.inst_ptrs = Box::new([]);
            storage.inst_names = Vec::new();
            hwctx.enabled_inst_extensions = ptr::null();
            hwctx.nb_enabled_inst_extensions = 0;
            return Ok(());
        }

        storage.inst_ptrs = owned
            .iter()
            .map(|name| name.as_ptr())
            .collect::<Vec<_>>()
            .into_boxed_slice();
        hwctx.enabled_inst_extensions = storage.inst_ptrs.as_ptr();
        hwctx.nb_enabled_inst_extensions = storage.inst_ptrs.len() as c_int;
        storage.inst_names = owned;
        Ok(())
    }

    pub fn set_enabled_device_extensions(&mut self, extensions: &[&str]) -> Result<(), Error> {
        if self.extensions.is_null() {
            return MissingExtensionStorageSnafu.fail();
        }
        if extensions.len() > c_int::MAX as usize {
            return TooManyExtensionsSnafu.fail();
        }

        let owned = extensions
            .iter()
            .map(|extension| CString::new(*extension).context(InvalidExtensionNameSnafu))
            .collect::<Result<Vec<_>, _>>()?;

        let storage = unsafe { &mut *self.extensions };
        let hwctx = unsafe { self.ptr.as_mut() };

        if owned.is_empty() {
            storage.dev_ptrs = Box::new([]);
            storage.dev_names = Vec::new();
            hwctx.enabled_dev_extensions = ptr::null();
            hwctx.nb_enabled_dev_extensions = 0;
            return Ok(());
        }

        storage.dev_ptrs = owned
            .iter()
            .map(|name| name.as_ptr())
            .collect::<Vec<_>>()
            .into_boxed_slice();
        hwctx.enabled_dev_extensions = storage.dev_ptrs.as_ptr();
        hwctx.nb_enabled_dev_extensions = storage.dev_ptrs.len() as c_int;
        storage.dev_names = owned;
        Ok(())
    }

    #[cfg(ffmpeg_7_1)]
    pub unsafe fn set_queue_families(&mut self, families: &[QueueFamily]) {
        let hwctx = unsafe { self.ptr.as_mut() };
        let families = &families[..families.len().min(hwctx.qf.len())];
        for (slot, family) in hwctx.qf.iter_mut().zip(families) {
            *slot = family.0;
        }
        hwctx.nb_qf = families.len() as c_int;

        #[cfg(not(ffmpeg_9_0))]
        set_legacy_queue_families(hwctx, families);
    }

    #[cfg(ffmpeg_9_0)]
    pub unsafe fn set_queue_flags(&mut self, flags: vk::DeviceQueueCreateFlags) {
        unsafe { self.ptr.as_mut().queue_flags = flags.as_raw() };
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn set_graphics_queue_family(&mut self, family: Option<(u32, u32)>) -> Result<(), Error> {
        let hwctx = unsafe { self.ptr.as_mut() };
        (hwctx.queue_family_index, hwctx.nb_graphics_queues) = queue_family(family)?;
        Ok(())
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn set_transfer_queue_family(&mut self, family: Option<(u32, u32)>) -> Result<(), Error> {
        let hwctx = unsafe { self.ptr.as_mut() };
        (hwctx.queue_family_tx_index, hwctx.nb_tx_queues) = queue_family(family)?;
        Ok(())
    }

    #[cfg(not(ffmpeg_7_1))]
    pub fn set_compute_queue_family(&mut self, family: Option<(u32, u32)>) -> Result<(), Error> {
        let hwctx = unsafe { self.ptr.as_mut() };
        (hwctx.queue_family_comp_index, hwctx.nb_comp_queues) = queue_family(family)?;
        Ok(())
    }

    #[cfg(all(not(ffmpeg_7_1), ffmpeg_5_0))]
    pub fn set_encode_queue_family(&mut self, family: Option<(u32, u32)>) -> Result<(), Error> {
        let hwctx = unsafe { self.ptr.as_mut() };
        (hwctx.queue_family_encode_index, hwctx.nb_encode_queues) = queue_family(family)?;
        Ok(())
    }

    #[cfg(all(not(ffmpeg_7_1), ffmpeg_5_0))]
    pub fn set_decode_queue_family(&mut self, family: Option<(u32, u32)>) -> Result<(), Error> {
        let hwctx = unsafe { self.ptr.as_mut() };
        (hwctx.queue_family_decode_index, hwctx.nb_decode_queues) = queue_family(family)?;
        Ok(())
    }

    #[cfg(not(ffmpeg_5_0))]
    pub(super) fn resolve_shared_queues(&mut self) {
        let hwctx = unsafe { self.ptr.as_mut() };
        if hwctx.queue_family_comp_index < 0 {
            hwctx.queue_family_comp_index = hwctx.queue_family_index;
        }
        if hwctx.queue_family_tx_index < 0 {
            hwctx.queue_family_tx_index = hwctx.queue_family_comp_index;
        }
    }

    pub(super) fn is_configured(&self) -> bool {
        let hwctx = unsafe { self.ptr.as_ref() };
        if hwctx.inst.is_null() || hwctx.phys_dev.is_null() || hwctx.act_dev.is_null() {
            return false;
        }

        #[cfg(ffmpeg_5_0)]
        if hwctx.get_proc_addr.is_none() {
            return false;
        }

        #[cfg(not(ffmpeg_5_0))]
        {
            hwctx.queue_family_index >= 0
                && hwctx.nb_graphics_queues > 0
                && (hwctx.nb_comp_queues > 0
                    || hwctx.queue_family_comp_index == hwctx.queue_family_index)
                && (hwctx.nb_tx_queues > 0
                    || hwctx.queue_family_tx_index == hwctx.queue_family_index
                    || hwctx.queue_family_tx_index == hwctx.queue_family_comp_index)
        }
        #[cfg(all(ffmpeg_5_0, not(ffmpeg_9_0)))]
        {
            hwctx.nb_comp_queues > 0 && hwctx.nb_tx_queues > 0
        }
        #[cfg(ffmpeg_9_0)]
        {
            let flags = self
                .queue_families()
                .iter()
                .fold(vk::QueueFlags::empty(), |flags, family| {
                    flags | family.flags()
                });
            flags.contains(vk::QueueFlags::COMPUTE | vk::QueueFlags::TRANSFER)
        }
    }
}

impl Extensions {
    pub(super) fn new() -> Self {
        Self {
            inst_names: Vec::new(),
            inst_ptrs: Box::new([]),
            dev_names: Vec::new(),
            dev_ptrs: Box::new([]),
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

    #[cfg(ffmpeg_5_0)]
    pub fn flags(&self) -> FrameFlags {
        let flags = unsafe { (&raw const self.ptr.as_ref().flags).cast::<u32>().read() };
        FrameFlags::from_bits_retain(flags)
    }

    #[cfg(ffmpeg_6_1)]
    pub fn img_flags(&self) -> vk::ImageCreateFlags {
        let img_flags = unsafe { self.ptr.as_ref().img_flags };
        vk::ImageCreateFlags::from_raw(img_flags)
    }

    #[cfg(ffmpeg_6_1)]
    pub fn formats(&self) -> &[vk::Format] {
        let formats = unsafe { &self.ptr.as_ref().format };
        let len = formats
            .iter()
            .take_while(|&&format| format != vk::Format::UNDEFINED.as_raw())
            .count();
        unsafe { slice::from_raw_parts(formats.as_ptr().cast(), len) }
    }

    #[cfg(ffmpeg_6_1)]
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
        unsafe { self.ptr.as_mut().usage = usage.as_raw() as c_int };
    }

    #[cfg(ffmpeg_5_0)]
    pub fn set_flags(&mut self, flags: FrameFlags) {
        unsafe {
            (&raw mut self.ptr.as_mut().flags)
                .cast::<u32>()
                .write(flags.bits());
        }
    }

    #[cfg(ffmpeg_6_1)]
    pub fn set_img_flags(&mut self, flags: vk::ImageCreateFlags) {
        unsafe { self.ptr.as_mut().img_flags = flags.as_raw() };
    }

    #[cfg(ffmpeg_6_1)]
    pub fn set_formats(&mut self, formats: &[vk::Format]) {
        let dst = unsafe { &mut self.ptr.as_mut().format };
        dst.fill(vk::Format::UNDEFINED.as_raw());
        for (slot, &format) in dst.iter_mut().zip(formats) {
            *slot = format.as_raw();
        }
    }

    #[cfg(ffmpeg_6_1)]
    pub fn set_layer_count(&mut self, count: u32) {
        unsafe { self.ptr.as_mut().nb_layers = count.min(c_int::MAX as u32) as c_int };
    }
}

impl<'a> Data<'a> {
    pub fn frames_ctx(&self) -> Option<FramesContext<Initialized>> {
        unsafe { FramesContext::ref_from_ptr((*self.frame.as_ptr()).hw_frames_ctx) }
    }

    pub fn sw_format(&self) -> Option<PixelFormat> {
        Some(self.frames_ctx()?.sw_format())
    }

    pub fn map(
        &self,
        format: Option<PixelFormat>,
        flags: MapFlags,
    ) -> Result<Frame<Video>, FrameError> {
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
        let sizes = unsafe { &self.ptr.as_ref().size };
        &sizes[..self.memory().len()]
    }

    pub fn flags(&self) -> vk::MemoryPropertyFlags {
        let flags = unsafe { self.ptr.as_ref().flags };
        vk::MemoryPropertyFlags::from_raw(flags as u32)
    }

    pub fn semaphores(&self) -> &'a [vk::Semaphore] {
        let semaphores = unsafe { &self.ptr.as_ref().sem };
        let len = semaphores
            .iter()
            .take_while(|&&raw| raw != vk::Semaphore::null().as_raw())
            .count();
        unsafe { slice::from_raw_parts(semaphores.as_ptr().cast(), len) }
    }

    #[cfg(ffmpeg_5_0)]
    pub fn offsets(&self) -> &'a [isize] {
        let len = self.images().len();
        let offsets = unsafe { &self.ptr.as_ref().offset };
        &offsets[..len]
    }

    #[cfg(ffmpeg_6_1)]
    pub fn lock(&self) -> Option<LockedData<'a>> {
        let frames_ctx = self.frames_ctx()?;
        let frames_ctx_ptr = NonNull::new(unsafe { (*frames_ctx.as_ptr()).data.cast() })?;
        let ptr = self.ptr;
        let len = self.images().len();
        let (lock, unlock) = {
            let hwctx = frames_ctx.hwctx().get::<Vulkan>()?;
            let raw = hwctx.ptr.as_ptr();
            unsafe { ((*raw).lock_frame?, (*raw).unlock_frame?) }
        };

        unsafe { lock(frames_ctx_ptr.as_ptr(), ptr.as_ptr()) };

        Some(LockedData {
            frames_ctx: frames_ctx_ptr,
            ptr,
            len,
            unlock,
            _frame: PhantomData,
        })
    }

    pub(crate) fn new(frame: &'a Frame<Video>) -> Option<Self> {
        let frame_ptr = frame.as_ptr();
        let ptr = NonNull::new(unsafe { (*frame_ptr).data[0] })?.cast();
        Some(Self { frame, ptr })
    }
}

#[cfg(ffmpeg_6_1)]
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
        let values = unsafe { &self.ptr.as_ref().sem_value };
        &values[..self.len]
    }

    pub fn sem_values_mut(&mut self) -> &mut [u64] {
        let values = unsafe { &mut self.ptr.as_mut().sem_value };
        &mut values[..self.len]
    }

    pub fn queue_families(&self) -> &[u32] {
        let families = unsafe { &self.ptr.as_ref().queue_family };
        &families[..self.len]
    }

    pub fn queue_families_mut(&mut self) -> &mut [u32] {
        let families = unsafe { &mut self.ptr.as_mut().queue_family };
        &mut families[..self.len]
    }
}

#[cfg(ffmpeg_6_1)]
impl Drop for LockedData<'_> {
    fn drop(&mut self) {
        unsafe { (self.unlock)(self.frames_ctx.as_ptr(), self.ptr.as_ptr()) };
    }
}

#[cfg(ffmpeg_7_1)]
impl QueueFamily {
    pub fn new(
        index: u32,
        count: u32,
        flags: vk::QueueFlags,
        video_capabilities: vk::VideoCodecOperationFlagsKHR,
    ) -> Option<Self> {
        if count == 0 {
            return None;
        }
        Some(Self(AVVulkanDeviceQueueFamily {
            idx: index.try_into().ok()?,
            num: count.try_into().ok()?,
            flags: flags.as_raw(),
            video_caps: video_capabilities.as_raw() as c_int,
        }))
    }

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
