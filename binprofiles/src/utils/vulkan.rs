//! Runtime probe for the Vulkan backend HWUI actually uses.
//!
//! `ro.hwui.use_vulkan` only says what the ROM intended. The driver can still
//! be unable to satisfy what `VulkanManager::initialize()` asks for, and on
//! Android 14+ HWUI aborts every app when that happens. The important check is
//! the first graphics queue family: HWUI requests two queues from it and dies
//! with `queueCount < kRequestedQueueCount` when the driver exposes only one.
//!
//! The probe talks to `libvulkan.so` directly at boot and caches the result in
//! `sys.azenith.vulkan_hwui`, so the manager and `setrender` can read it through
//! the normal property interface instead of guessing from the ROM flag.

use crate::utils::logging::{log_info, log_warn};
use crate::utils::props::{getprop, setprop};
use std::ffi::{c_char, c_void};
use std::ptr;

/// `1` = HWUI Vulkan can safely initialize, `0` = it cannot, unset = not probed.
pub const PROBE_PROP: &str = "sys.azenith.vulkan_hwui";

const VK_SUCCESS: i32 = 0;
const VK_MAKE_VERSION_1_1: u32 = (1 << 22) | (1 << 12);
const VK_QUEUE_GRAPHICS_BIT: u32 = 0x0000_0001;

#[repr(C)]
struct VkApplicationInfo {
    s_type: u32,
    p_next: *const c_void,
    p_application_name: *const c_char,
    application_version: u32,
    p_engine_name: *const c_char,
    engine_version: u32,
    api_version: u32,
}

#[repr(C)]
struct VkInstanceCreateInfo {
    s_type: u32,
    p_next: *const c_void,
    flags: u32,
    p_application_info: *const VkApplicationInfo,
    enabled_layer_count: u32,
    pp_enabled_layer_names: *const *const c_char,
    enabled_extension_count: u32,
    pp_enabled_extension_names: *const *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkQueueFamilyProperties {
    queue_flags: u32,
    queue_count: u32,
    timestamp_valid_bits: u32,
    min_image_transfer_granularity: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct VkExtensionProperties {
    extension_name: [c_char; 256],
    spec_version: u32,
}

type PfnEnumerateInstanceVersion = unsafe extern "C" fn(*mut u32) -> i32;
type PfnCreateInstance =
    unsafe extern "C" fn(*const VkInstanceCreateInfo, *const c_void, *mut *mut c_void) -> i32;
type PfnDestroyInstance = unsafe extern "C" fn(*mut c_void, *const c_void);
type PfnEnumeratePhysicalDevices =
    unsafe extern "C" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type PfnGetPhysicalDeviceProperties = unsafe extern "C" fn(*mut c_void, *mut c_void);
type PfnGetPhysicalDeviceQueueFamilyProperties =
    unsafe extern "C" fn(*mut c_void, *mut u32, *mut VkQueueFamilyProperties);
type PfnEnumerateInstanceExtensionProperties =
    unsafe extern "C" fn(*const c_char, *mut u32, *mut VkExtensionProperties) -> i32;
type PfnEnumerateDeviceExtensionProperties = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *mut u32,
    *mut VkExtensionProperties,
) -> i32;

unsafe fn load<T: Copy>(lib: *mut c_void, name: &[u8]) -> Option<T> {
    let ptr = unsafe { libc::dlsym(lib, name.as_ptr().cast()) };
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&ptr) })
    }
}

fn has_extension(list: &[VkExtensionProperties], wanted: &[u8]) -> bool {
    list.iter().any(|entry| {
        let name = entry
            .extension_name
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8)
            .collect::<Vec<u8>>();
        name.as_slice() == wanted
    })
}

unsafe fn collect_instance_extensions(
    enumerate: PfnEnumerateInstanceExtensionProperties,
) -> Vec<VkExtensionProperties> {
    let mut count = 0u32;
    if unsafe { enumerate(ptr::null(), &mut count, ptr::null_mut()) } != VK_SUCCESS || count == 0 {
        return Vec::new();
    }
    let mut list = vec![
        VkExtensionProperties {
            extension_name: [0; 256],
            spec_version: 0,
        };
        count as usize
    ];
    if unsafe { enumerate(ptr::null(), &mut count, list.as_mut_ptr()) } != VK_SUCCESS {
        return Vec::new();
    }
    list.truncate(count as usize);
    list
}

unsafe fn collect_device_extensions(
    enumerate: PfnEnumerateDeviceExtensionProperties,
    device: *mut c_void,
) -> Vec<VkExtensionProperties> {
    let mut count = 0u32;
    if unsafe { enumerate(device, ptr::null(), &mut count, ptr::null_mut()) } != VK_SUCCESS
        || count == 0
    {
        return Vec::new();
    }
    let mut list = vec![
        VkExtensionProperties {
            extension_name: [0; 256],
            spec_version: 0,
        };
        count as usize
    ];
    if unsafe { enumerate(device, ptr::null(), &mut count, list.as_mut_ptr()) } != VK_SUCCESS {
        return Vec::new();
    }
    list.truncate(count as usize);
    list
}

unsafe fn probe_vulkan() -> bool {
    let lib = unsafe {
        libc::dlopen(
            b"libvulkan.so\0".as_ptr().cast(),
            libc::RTLD_NOW,
        )
    };
    if lib.is_null() {
        return false;
    }

    let result = unsafe { probe_with_lib(lib) };
    unsafe { libc::dlclose(lib) };
    result
}

unsafe fn probe_with_lib(lib: *mut c_void) -> bool {
    let Some(enumerate_version) =
        (unsafe { load::<PfnEnumerateInstanceVersion>(lib, b"vkEnumerateInstanceVersion\0") })
    else {
        return false;
    };
    let Some(create_instance) =
        (unsafe { load::<PfnCreateInstance>(lib, b"vkCreateInstance\0") })
    else {
        return false;
    };
    let Some(destroy_instance) =
        (unsafe { load::<PfnDestroyInstance>(lib, b"vkDestroyInstance\0") })
    else {
        return false;
    };
    let Some(enumerate_devices) =
        (unsafe { load::<PfnEnumeratePhysicalDevices>(lib, b"vkEnumeratePhysicalDevices\0") })
    else {
        return false;
    };
    let Some(get_properties) = (unsafe {
        load::<PfnGetPhysicalDeviceProperties>(lib, b"vkGetPhysicalDeviceProperties\0")
    }) else {
        return false;
    };
    let Some(get_queue_properties) = (unsafe {
        load::<PfnGetPhysicalDeviceQueueFamilyProperties>(
            lib,
            b"vkGetPhysicalDeviceQueueFamilyProperties\0",
        )
    }) else {
        return false;
    };
    let Some(enumerate_instance_extensions) = (unsafe {
        load::<PfnEnumerateInstanceExtensionProperties>(
            lib,
            b"vkEnumerateInstanceExtensionProperties\0",
        )
    }) else {
        return false;
    };
    let Some(enumerate_device_extensions) = (unsafe {
        load::<PfnEnumerateDeviceExtensionProperties>(
            lib,
            b"vkEnumerateDeviceExtensionProperties\0",
        )
    }) else {
        return false;
    };

    let mut instance_version = 0u32;
    if unsafe { enumerate_version(&mut instance_version) } != VK_SUCCESS
        || instance_version < VK_MAKE_VERSION_1_1
    {
        return false;
    }

    let instance_extensions =
        unsafe { collect_instance_extensions(enumerate_instance_extensions) };
    if !has_extension(&instance_extensions, b"VK_KHR_surface")
        || !has_extension(&instance_extensions, b"VK_KHR_android_surface")
    {
        return false;
    }

    let app_info = VkApplicationInfo {
        s_type: 0, // VK_STRUCTURE_TYPE_APPLICATION_INFO
        p_next: ptr::null(),
        p_application_name: b"AZenith\0".as_ptr().cast(),
        application_version: 0,
        p_engine_name: b"AZenith\0".as_ptr().cast(),
        engine_version: 0,
        api_version: VK_MAKE_VERSION_1_1,
    };
    let create_info = VkInstanceCreateInfo {
        s_type: 1, // VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO
        p_next: ptr::null(),
        flags: 0,
        p_application_info: &app_info,
        enabled_layer_count: 0,
        pp_enabled_layer_names: ptr::null(),
        enabled_extension_count: 0,
        pp_enabled_extension_names: ptr::null(),
    };

    let mut instance: *mut c_void = ptr::null_mut();
    if unsafe { create_instance(&create_info, ptr::null(), &mut instance) } != VK_SUCCESS
        || instance.is_null()
    {
        return false;
    }

    let mut supported = false;
    let mut device_count = 0u32;
    if unsafe { enumerate_devices(instance, &mut device_count, ptr::null_mut()) } == VK_SUCCESS
        && device_count > 0
    {
        let mut devices = vec![ptr::null_mut(); device_count as usize];
        if unsafe { enumerate_devices(instance, &mut device_count, devices.as_mut_ptr()) }
            == VK_SUCCESS
        {
            for &device in devices.iter().take(device_count as usize) {
                if device.is_null() {
                    continue;
                }

                // VkPhysicalDeviceProperties starts with apiVersion; the rest
                // of the struct is larger than we need, so read into a buffer.
                let mut properties = [0u8; 1024];
                unsafe { get_properties(device, properties.as_mut_ptr().cast()) };
                let api_version =
                    u32::from_ne_bytes(properties[0..4].try_into().unwrap_or([0; 4]));
                if api_version < VK_MAKE_VERSION_1_1 {
                    continue;
                }

                let mut family_count = 0u32;
                unsafe { get_queue_properties(device, &mut family_count, ptr::null_mut()) };
                if family_count == 0 {
                    continue;
                }
                let mut families = vec![
                    VkQueueFamilyProperties {
                        queue_flags: 0,
                        queue_count: 0,
                        timestamp_valid_bits: 0,
                        min_image_transfer_granularity: [0; 3],
                    };
                    family_count as usize
                ];
                unsafe {
                    get_queue_properties(device, &mut family_count, families.as_mut_ptr())
                };

                // HWUI takes the first graphics family and requests two queues
                // from it. A driver with only one such queue aborts at boot.
                let graphics_ok = families
                    .iter()
                    .find(|family| family.queue_flags & VK_QUEUE_GRAPHICS_BIT != 0)
                    .map(|family| family.queue_count >= 2)
                    .unwrap_or(false);
                if !graphics_ok {
                    continue;
                }

                let device_extensions =
                    unsafe { collect_device_extensions(enumerate_device_extensions, device) };
                if !has_extension(&device_extensions, b"VK_KHR_swapchain")
                    || !has_extension(&device_extensions, b"VK_KHR_external_semaphore_fd")
                {
                    continue;
                }

                supported = true;
                break;
            }
        }
    }

    unsafe { destroy_instance(instance, ptr::null()) };
    supported
}

/// Probe the driver and cache the answer in `sys.azenith.vulkan_hwui`.
pub fn refresh_probe() -> bool {
    let supported = unsafe { probe_vulkan() };
    setprop(PROBE_PROP, if supported { "1" } else { "0" });
    if supported {
        log_info("vulkan", "HWUI Vulkan probe: supported");
    } else {
        log_warn(
            "vulkan",
            "HWUI Vulkan probe: unsupported (queue or extension requirements not met)",
        );
    }
    supported
}

/// Cached probe result, or `None` when the device has not been probed yet.
pub fn cached_vulkan_enabled() -> Option<bool> {
    match getprop(PROBE_PROP).trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}
