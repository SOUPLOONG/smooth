//! Optional read-only sensors for the processor island. Owned by the existing stats worker.
use std::{
    ffi::c_void,
    time::{Duration, Instant},
};
use windows::core::{s, w};
use windows::Win32::{
    Foundation::*,
    System::{LibraryLoader::*, Memory::*, Threading::*},
};

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Readings {
    pub hottest: Option<u8>,
    pub gpu: Option<u8>,
    pub load: Option<u8>,
}

// The elevated CPU reader only publishes a temperature and a boot-relative timestamp.
// A local mutex expresses demand. There is no command or process-launch IPC.
const DEMAND: windows::core::PCWSTR = w!("Local\\SmoothThermal.Request.2");
const PAGE: windows::core::PCWSTR = w!("Local\\SmoothThermal.Cpu.2");
/// Owned by the configured CPU island, independently of the GPU worker.
pub struct Demand(HANDLE);
impl Demand {
    pub fn open() -> Option<Self> {
        unsafe { CreateMutexW(None, false, DEMAND) }.ok().map(Self)
    }
}
impl Drop for Demand {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
fn decode(word: u64, now: u64) -> Option<u8> {
    let temp = word as u8;
    let age = now.checked_sub(word >> 8)?;
    (age <= 7000 && (1..=125).contains(&temp)).then_some(temp)
}
/// One read of the latest sample. Never starts hardware or waits for a poll.
pub fn cpu_temp() -> Option<u8> {
    unsafe {
        let map = OpenFileMappingW(FILE_MAP_READ.0, false, PAGE).ok()?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 8);
        let _ = CloseHandle(map);
        if view.Value.is_null() {
            return None;
        }
        let word = std::ptr::read_volatile(view.Value.cast::<u64>());
        let _ = UnmapViewOfFile(view);
        decode(word, windows::Win32::System::SystemInformation::GetTickCount64())
    }
}

type Device = *mut c_void;
type End = unsafe extern "C" fn() -> i32;
type Temp = unsafe extern "C" fn(Device, u32, *mut u32) -> i32;
type Usage = unsafe extern "C" fn(Device, *mut [u32; 2]) -> i32;
struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}
struct Nvidia {
    _lib: Library,
    end: End,
    temp: Temp,
    usage: Option<Usage>,
    device: Device,
}
impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            (self.end)();
        }
    }
}
impl Nvidia {
    fn open() -> Option<Self> {
        unsafe {
            // Only the installed driver, never a DLL beside the executable.
            let lib = Library(LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?);
            let init: End = std::mem::transmute(GetProcAddress(lib.0, s!("nvmlInit_v2"))?);
            let end: End = std::mem::transmute(GetProcAddress(lib.0, s!("nvmlShutdown"))?);
            let by_index: unsafe extern "C" fn(u32, *mut Device) -> i32 = std::mem::transmute(GetProcAddress(lib.0, s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let temp: Temp = std::mem::transmute(GetProcAddress(lib.0, s!("nvmlDeviceGetTemperature"))?);
            let usage: Option<Usage> = std::mem::transmute(GetProcAddress(lib.0, s!("nvmlDeviceGetUtilizationRates")));
            if init() != 0 {
                return None;
            }
            let mut nv = Self { _lib: lib, end, temp, usage, device: std::ptr::null_mut() };
            if by_index(0, &mut nv.device) != 0 || nv.device.is_null() {
                return None;
            }
            Some(nv)
        }
    }
    fn read(&self) -> Option<(u8, Option<u8>)> {
        let mut degrees = 0;
        let mut rates = [0; 2];
        unsafe {
            if (self.temp)(self.device, 0, &mut degrees) != 0 || !(1..=125).contains(&degrees) {
                return None;
            }
            let load = self.usage.and_then(|f| (f(self.device, &mut rates) == 0 && rates[0] <= 100).then_some(rates[0] as u8));
            Some((degrees as u8, load))
        }
    }
}

#[derive(Default)]
pub struct Monitor {
    request: Option<Demand>,
    nv: Option<Nvidia>,
    failed: Option<Instant>,
    last: Option<(Instant, bool, bool, Readings)>,
}
impl Monitor {
    pub fn sample(&mut self, cpu: bool, gpu: bool) -> Readings {
        let gpu = gpu && !crate::power::battery().is_some_and(|b| !b.plugged || b.saver);
        if let Some((at, c, g, value)) = self.last {
            if (cpu, gpu) == (c, g) && at.elapsed() < Duration::from_millis(1850) {
                return value;
            }
        }
        let mut value = Readings::default();
        if cpu {
            if self.request.is_none() {
                self.request = Demand::open();
            }
            value.hottest = cpu_temp();
        } else {
            self.request = None;
        }
        if !gpu {
            self.nv = None;
            self.failed = None;
        } else if !self.failed.is_some_and(|at| at.elapsed() < Duration::from_secs(25)) {
            if self.nv.is_none() {
                self.nv = Nvidia::open();
            }
            if let Some((temp, load)) = self.nv.as_ref().and_then(Nvidia::read) {
                value.gpu = Some(temp);
                value.load = load;
                self.failed = None;
            } else {
                self.nv = None;
                self.failed = Some(Instant::now());
            }
        }
        self.last = Some((Instant::now(), cpu, gpu, value));
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_stale_unavailable_and_future() {
        let packed = (12345 << 8) | 67;
        assert_eq!(decode(packed, 12345), Some(67));
        assert_eq!(decode(packed, 19346), None);
        assert_eq!(decode(packed, 12344), None);
        assert_eq!(decode(12345 << 8, 12345), None);
        assert_eq!(decode((12345 << 8) | 255, 12345), None);
    }
    #[test]
    fn disabled_returns_empty() {
        assert_eq!(Monitor::default().sample(false, false), Readings::default());
    }
}
