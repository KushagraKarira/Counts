use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs};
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

    #[cfg(target_os = "linux")]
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
/// Manual-tear printers like **Seznik DEV** work best with `auto_cut = false` (strips `GS V` cut commands).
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

/// Sends raw ESC/POS bytes directly to a thermal printer (Seznik DEV, POS-58, 80mm LAN/USB/BT).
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
        ThermalTransport::SystemQueue => {
            let tmp_path = std::env::temp_dir().join(format!(
                "counts-thermal-{}.bin",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            fs::write(&tmp_path, &payload)
                .map_err(|e| format!("Failed to stage print job: {e}"))?;
            let res = send_via_system_queue(trimmed, &tmp_path);
            let _ = fs::remove_file(&tmp_path);
            res
        }
    }
}

#[cfg(target_os = "linux")]
fn send_via_system_queue(queue: &str, tmp_path: &Path) -> Result<String, String> {
    let mut cmd = Command::new("lp");
    cmd.arg("-o").arg("raw");
    if !queue.is_empty() {
        cmd.arg("-d").arg(queue);
    }
    cmd.arg(tmp_path);
    let out = cmd.output().map_err(|e| {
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
fn send_via_system_queue(queue: &str, tmp_path: &Path) -> Result<String, String> {
    let path_esc = tmp_path.to_string_lossy().replace('\'', "''");
    let queue_esc = queue.replace('\'', "''");
    // Direct Win32 RAW spooler write so Windows sends ESC/POS bytes unmodified to Seznik DEV / POS-58.
    let ps = format!(
        r#"
$ErrorActionPreference = 'Stop'
$printer = '{queue_esc}'
if ([string]::IsNullOrWhiteSpace($printer)) {{
    $printer = (Get-CimInstance Win32_Printer | Where-Object {{ $_.Default }} | Select-Object -First 1 -ExpandProperty Name)
}}
if ([string]::IsNullOrWhiteSpace($printer)) {{ throw 'No default printer found. Select your Seznik DEV printer in Settings.' }}
$bytes = [System.IO.File]::ReadAllBytes('{path_esc}')
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class RawPrinterHelper {{
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Ansi)]
    public class DOCINFOA {{
        [MarshalAs(UnmanagedType.LPStr)] public string pDocName;
        [MarshalAs(UnmanagedType.LPStr)] public string pOutputFile;
        [MarshalAs(UnmanagedType.LPStr)] public string pDataType;
    }}
    [DllImport("winspool.Drv", EntryPoint="OpenPrinterA", SetLastError=true, CharSet=CharSet.Ansi)]
    public static extern bool OpenPrinter(string src, out IntPtr hPrinter, IntPtr pd);
    [DllImport("winspool.Drv", SetLastError=true)]
    public static extern bool ClosePrinter(IntPtr hPrinter);
    [DllImport("winspool.Drv", EntryPoint="StartDocPrinterA", SetLastError=true, CharSet=CharSet.Ansi)]
    public static extern bool StartDocPrinter(IntPtr hPrinter, Int32 level, [In] DOCINFOA di);
    [DllImport("winspool.Drv", SetLastError=true)]
    public static extern bool EndDocPrinter(IntPtr hPrinter);
    [DllImport("winspool.Drv", SetLastError=true)]
    public static extern bool StartPagePrinter(IntPtr hPrinter);
    [DllImport("winspool.Drv", SetLastError=true)]
    public static extern bool EndPagePrinter(IntPtr hPrinter);
    [DllImport("winspool.Drv", SetLastError=true)]
    public static extern bool WritePrinter(IntPtr hPrinter, IntPtr pBytes, Int32 dwCount, out Int32 dwWritten);
    public static void Send(string name, byte[] data) {{
        IntPtr h = IntPtr.Zero;
        if (!OpenPrinter(name, out h, IntPtr.Zero)) throw new Exception("Cannot open printer: " + name);
        try {{
            DOCINFOA di = new DOCINFOA {{ pDocName = "Counts Thermal Slip", pDataType = "RAW" }};
            if (!StartDocPrinter(h, 1, di)) throw new Exception("StartDocPrinter failed");
            try {{
                if (!StartPagePrinter(h)) throw new Exception("StartPagePrinter failed");
                IntPtr ptr = Marshal.AllocCoTaskMem(data.Length);
                try {{
                    Marshal.Copy(data, 0, ptr, data.Length);
                    int written = 0;
                    if (!WritePrinter(h, ptr, data.Length, out written)) throw new Exception("WritePrinter failed");
                }} finally {{ Marshal.FreeCoTaskMem(ptr); }}
                EndPagePrinter(h);
            }} finally {{ EndDocPrinter(h); }}
        }} finally {{ ClosePrinter(h); }}
    }}
}}
"@
[RawPrinterHelper]::Send($printer, $bytes)
Write-Output $printer
"#
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to invoke Windows spooler: {e}"))?;
    if out.status.success() {
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(format!("Sent raw thermal slip to {name}."))
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(format!("Windows thermal print failed: {stderr}"))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn send_via_system_queue(_queue: &str, _tmp_path: &Path) -> Result<String, String> {
    Err("Direct OS queue printing is supported on Windows and Linux.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_cut_commands_for_manual_tear_printers_like_seznik_dev() {
        let raw = vec![0x1B, 0x40, b'H', b'i', 0x0A, 0x1D, 0x56, 0x42, 0x00];
        let manual = prepare_escpos_payload(&raw, 1, false);
        assert!(!manual.windows(2).any(|w| w == [0x1D, 0x56]));
        assert!(manual.ends_with(b"\n\n\n\n"));

        let cut = prepare_escpos_payload(&raw, 2, true);
        assert_eq!(cut.windows(2).filter(|w| *w == [0x1D, 0x56]).count(), 2);
    }
}
