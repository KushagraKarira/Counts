use std::fs::OpenOptions;
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::path::Path;
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalTransport {
    SystemQueue,
    DevicePath,
    RawTcp,
}

/// Discovers available OS printer queues and direct USB/Bluetooth thermal devices for Settings dropdowns.
pub fn discover_thermal_printers() -> Vec<String> {
    let mut found = Vec::new();

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if let Ok(out) = Command::new("lpstat").arg("-e").output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let name = line.trim();
                if !name.is_empty() {
                    found.push(name.to_string());
                }
            }
        }
        for pattern in ["/dev/usb/lp", "/dev/rfcomm", "/dev/ttyUSB", "/dev/ttyACM"] {
            for idx in 0..4 {
                let dev = format!("{pattern}{idx}");
                if Path::new(&dev).exists() {
                    found.push(dev);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(out) = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-Printer | Select-Object -ExpandProperty Name",
            ])
            .output()
            && out.status.success()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let name = line.trim();
                if !name.is_empty() {
                    found.push(name.to_string());
                }
            }
        }
    }

    found.sort();
    found.dedup();
    found
}

/// Prepares raw ESC/POS bytes for the configured tear-bar / auto-cutter behavior.
/// Manual-tear thermal printers work best with `auto_cut = false` (strips `GS V` cut commands).
pub fn prepare_escpos_payload(raw: &[u8], copies: u8, auto_cut: bool) -> Vec<u8> {
    let base = if auto_cut {
        raw.to_vec()
    } else {
        strip_cut_commands(raw)
    };
    let count = copies.clamp(1, 5) as usize;
    let mut out = Vec::with_capacity(base.len() * count + count * 4);
    for i in 0..count {
        out.extend_from_slice(&base);
        if !auto_cut && !out.ends_with(b"\n\n\n") {
            out.extend_from_slice(b"\n\n\n\n");
        }
        if i + 1 < count {
            out.extend_from_slice(b"\n");
        }
    }
    out
}

fn strip_cut_commands(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        // ESC/POS partial/full cut: GS V m (1D 56 00|01|41|42) or GS V m n (1D 56 41|42 n)
        if raw[i] == 0x1D && i + 1 < raw.len() && raw[i + 1] == 0x56 {
            if i + 2 < raw.len() && matches!(raw[i + 2], 0x41 | 0x42 | 0x61 | 0x62) {
                i += 4.min(raw.len() - i);
            } else {
                i += 3.min(raw.len() - i);
            }
            continue;
        }
        out.push(raw[i]);
        i += 1;
    }
    out
}

/// Sends raw ESC/POS bytes directly to a thermal printer (58mm/80mm USB, Bluetooth, or LAN).
pub fn send_escpos_raw(
    transport: ThermalTransport,
    target: &str,
    raw_bytes: &[u8],
    copies: u8,
    auto_cut: bool,
) -> Result<String, String> {
    let payload = prepare_escpos_payload(raw_bytes, copies, auto_cut);
    let trimmed = target.trim();

    match transport {
        ThermalTransport::DevicePath => {
            if trimmed.is_empty() {
                return Err(
                    "Set a printer device/port in Settings (e.g. /dev/usb/lp0, /dev/rfcomm0, or COM3)."
                        .into(),
                );
            }
            let mut file = OpenOptions::new()
                .write(true)
                .open(trimmed)
                .map_err(|e| format!("Could not open thermal device '{trimmed}': {e}"))?;
            file.write_all(&payload)
                .map_err(|e| format!("Write to '{trimmed}' failed: {e}"))?;
            let _ = file.flush();
            Ok(format!("Sent {} bytes to {trimmed}.", payload.len()))
        }
        ThermalTransport::RawTcp => {
            if trimmed.is_empty() {
                return Err(
                    "Set a network printer IP:port in Settings (e.g. 192.168.1.50:9100).".into(),
                );
            }
            let addr_str = if trimmed.contains(':') {
                trimmed.to_string()
            } else {
                format!("{trimmed}:9100")
            };
            let addr = addr_str
                .to_socket_addrs()
                .map_err(|e| format!("Invalid printer address '{addr_str}': {e}"))?
                .next()
                .ok_or_else(|| format!("Could not resolve printer address '{addr_str}'."))?;
            let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
                .map_err(|e| format!("Could not connect to printer at {addr_str}: {e}"))?;
            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
            stream
                .write_all(&payload)
                .map_err(|e| format!("TCP print write failed: {e}"))?;
            let _ = stream.flush();
            Ok(format!("Printed {} bytes to {addr_str}.", payload.len()))
        }
        ThermalTransport::SystemQueue => send_via_system_queue(trimmed, &payload),
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn send_via_system_queue(queue: &str, payload: &[u8]) -> Result<String, String> {
    let tmp_path = std::env::temp_dir().join(format!(
        "counts-thermal-{}.bin",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&tmp_path, payload).map_err(|e| format!("Failed to stage print job: {e}"))?;
    let mut cmd = Command::new("lp");
    cmd.arg("-o").arg("raw");
    if !queue.is_empty() {
        cmd.arg("-d").arg(queue);
    }
    cmd.arg(&tmp_path);
    let out = cmd.output();
    let _ = std::fs::remove_file(&tmp_path);
    let out = out.map_err(|e| {
        format!("Could not run `lp` (install CUPS or switch to Direct Device mode): {e}")
    })?;
    if out.status.success() {
        let label = if queue.is_empty() {
            "default printer"
        } else {
            queue
        };
        Ok(format!("Sent raw thermal slip to {label}."))
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(format!(
            "Thermal print failed ({stderr}). Check printer name in Settings & Updates."
        ))
    }
}

#[cfg(target_os = "windows")]
fn send_via_system_queue(queue: &str, payload: &[u8]) -> Result<String, String> {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    #[repr(C)]
    struct DocInfo1W {
        p_doc_name: *const u16,
        p_output_file: *const u16,
        p_data_type: *const u16,
    }

    #[link(name = "winspool")]
    unsafe extern "system" {
        fn GetDefaultPrinterW(psz_buffer: *mut u16, pcch_buffer: *mut u32) -> i32;
        fn OpenPrinterW(
            p_printer_name: *const u16,
            ph_printer: *mut *mut c_void,
            p_default: *const c_void,
        ) -> i32;
        fn ClosePrinter(h_printer: *mut c_void) -> i32;
        fn StartDocPrinterW(
            h_printer: *mut c_void,
            level: u32,
            p_doc_info: *const DocInfo1W,
        ) -> u32;
        fn EndDocPrinter(h_printer: *mut c_void) -> i32;
        fn StartPagePrinter(h_printer: *mut c_void) -> i32;
        fn EndPagePrinter(h_printer: *mut c_void) -> i32;
        fn WritePrinter(
            h_printer: *mut c_void,
            p_buf: *const c_void,
            cb_buf: u32,
            pc_written: *mut u32,
        ) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn default_printer_name() -> Result<String, String> {
        let mut needed: u32 = 0;
        // First call queries the required UTF-16 buffer length (including null terminator).
        unsafe {
            GetDefaultPrinterW(ptr::null_mut(), &mut needed);
        }
        if needed == 0 {
            return Err(
                "No default printer found. Select your thermal printer in Settings.".into(),
            );
        }
        let mut buf = vec![0u16; needed as usize];
        let ok = unsafe { GetDefaultPrinterW(buf.as_mut_ptr(), &mut needed) };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            return Err(format!("Could not read default Windows printer: {err}"));
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let name = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        if name.is_empty() {
            return Err(
                "No default printer found. Select your thermal printer in Settings.".into(),
            );
        }
        Ok(name)
    }

    let printer_name = if queue.is_empty() {
        default_printer_name()?
    } else {
        queue.to_string()
    };
    let printer_w = to_wide(&printer_name);
    let doc_name_w = to_wide("Counts Thermal Slip");
    let data_type_w = to_wide("RAW");

    let mut handle: *mut c_void = ptr::null_mut();
    let opened = unsafe { OpenPrinterW(printer_w.as_ptr(), &mut handle, ptr::null()) };
    if opened == 0 || handle.is_null() {
        let err = std::io::Error::last_os_error();
        return Err(format!(
            "Cannot open Windows printer '{printer_name}': {err}"
        ));
    }

    struct PrinterGuard(*mut c_void);
    impl Drop for PrinterGuard {
        fn drop(&mut self) {
            unsafe {
                ClosePrinter(self.0);
            }
        }
    }
    let _guard = PrinterGuard(handle);

    let doc_info = DocInfo1W {
        p_doc_name: doc_name_w.as_ptr(),
        p_output_file: ptr::null(),
        p_data_type: data_type_w.as_ptr(),
    };
    let job_id = unsafe { StartDocPrinterW(handle, 1, &doc_info) };
    if job_id == 0 {
        let err = std::io::Error::last_os_error();
        return Err(format!(
            "Windows StartDocPrinter failed for '{printer_name}': {err}"
        ));
    }

    struct DocGuard(*mut c_void);
    impl Drop for DocGuard {
        fn drop(&mut self) {
            unsafe {
                EndDocPrinter(self.0);
            }
        }
    }
    let _doc_guard = DocGuard(handle);

    if unsafe { StartPagePrinter(handle) } == 0 {
        let err = std::io::Error::last_os_error();
        return Err(format!(
            "Windows StartPagePrinter failed for '{printer_name}': {err}"
        ));
    }

    struct PageGuard(*mut c_void);
    impl Drop for PageGuard {
        fn drop(&mut self) {
            unsafe {
                EndPagePrinter(self.0);
            }
        }
    }
    let _page_guard = PageGuard(handle);

    let mut offset = 0usize;
    while offset < payload.len() {
        let chunk_len = (payload.len() - offset).min(u32::MAX as usize) as u32;
        let mut written: u32 = 0;
        let ok = unsafe {
            WritePrinter(
                handle,
                payload[offset..].as_ptr() as *const c_void,
                chunk_len,
                &mut written,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            return Err(format!(
                "Windows WritePrinter failed for '{printer_name}': {err}"
            ));
        }
        if written == 0 {
            return Err(format!(
                "Windows WritePrinter stalled after {offset}/{} bytes on '{printer_name}'.",
                payload.len()
            ));
        }
        offset += written as usize;
    }

    Ok(format!("Sent raw thermal slip to {printer_name}."))
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn send_via_system_queue(_queue: &str, _payload: &[u8]) -> Result<String, String> {
    Err("Direct OS queue printing is supported on Windows, Linux, and macOS.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_cut_commands_for_manual_tear_thermal_printers() {
        let raw = vec![0x1B, 0x40, b'H', b'i', 0x0A, 0x1D, 0x56, 0x42, 0x00];
        let manual = prepare_escpos_payload(&raw, 1, false);
        assert!(!manual.windows(2).any(|w| w == [0x1D, 0x56]));
        assert!(manual.ends_with(b"\n\n\n\n"));

        let cut = prepare_escpos_payload(&raw, 2, true);
        assert_eq!(cut.windows(2).filter(|w| *w == [0x1D, 0x56]).count(), 2);
    }
}
