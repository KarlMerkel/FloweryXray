#[derive(Debug, Clone, Copy, Default)]
pub struct TunByteCounters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// Читает реальные счётчики байтов TUN-адаптера через нативный Win32 API (GetIfTable2),
/// без запуска PowerShell или сторонних утилит.
#[cfg(windows)]
pub fn read_tun_counters(interface_name: &str) -> Option<TunByteCounters> {
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    let needle = interface_name.to_lowercase();
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return None;
        }
        let table = &*table_ptr;
        let rows = std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
        let mut exact_down: Option<TunByteCounters> = None;
        let mut wintun_up: Option<TunByteCounters> = None;
        let mut result = None;

        for row in rows {
            let alias = utf16_z(&row.Alias);
            let desc = utf16_z(&row.Description);
            let a_low = alias.to_lowercase();
            let d_low = desc.to_lowercase();
            let is_up = row.OperStatus == IfOperStatusUp;
            let counters = TunByteCounters {
                rx_bytes: row.InOctets,
                tx_bytes: row.OutOctets,
            };

            let is_exact = (!needle.is_empty() && a_low.contains(&needle))
                || a_low.contains("flowerytun");
            if is_exact && is_up {
                result = Some(counters);
                break;
            }
            if is_exact && exact_down.is_none() {
                exact_down = Some(counters);
            } else if d_low.contains("wintun") && is_up && wintun_up.is_none() {
                wintun_up = Some(counters);
            }
        }
        FreeMibTable(table_ptr as *const _);
        result.or(wintun_up).or(exact_down)
    }
}

#[cfg(windows)]
pub fn is_tun_adapter_up(interface_name: &str) -> bool {
    use windows::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

    let needle = interface_name.to_lowercase();
    unsafe {
        let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table_ptr).is_err() || table_ptr.is_null() {
            return false;
        }
        let table = &*table_ptr;
        let rows = std::slice::from_raw_parts(table.Table.as_ptr(), table.NumEntries as usize);
        let up = rows.iter().any(|row| {
            let a_low = utf16_z(&row.Alias).to_lowercase();
            let is_exact = (!needle.is_empty() && a_low.contains(&needle))
                || a_low.contains("flowerytun");
            is_exact && row.OperStatus == IfOperStatusUp
        });
        FreeMibTable(table_ptr as *const _);
        up
    }
}

#[cfg(not(windows))]
pub fn is_tun_adapter_up(interface_name: &str) -> bool {
    read_tun_counters(interface_name).is_some()
}

#[cfg(windows)]
fn utf16_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(target_os = "linux")]
pub fn read_tun_counters(interface_name: &str) -> Option<TunByteCounters> {
    let text = std::fs::read_to_string("/proc/net/dev").ok()?;
    let needle = interface_name.to_lowercase();
    let mut fallback = None;
    for line in text.lines().skip(2) {
        let (iface, rest) = line.split_once(':')?;
        let name = iface.trim().to_lowercase();
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() < 9 {
            continue;
        }
        let rx = cols[0].parse::<u64>().ok()?;
        let tx = cols[8].parse::<u64>().ok()?;
        let counters = TunByteCounters { rx_bytes: rx, tx_bytes: tx };
        if (!needle.is_empty() && name == needle) || name.contains("flowerytun") {
            return Some(counters);
        }
        if (name.starts_with("tun") || name.starts_with("utun")) && fallback.is_none() {
            fallback = Some(counters);
        }
    }
    fallback
}

#[cfg(target_os = "macos")]
pub fn read_tun_counters(interface_name: &str) -> Option<TunByteCounters> {
    let out = std::process::Command::new("netstat")
        .args(["-ib"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let needle = interface_name.to_lowercase();
    let mut fallback = None;
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let name = cols[0].to_lowercase();
        if !name.starts_with("utun") && !name.contains(&needle) {
            continue;
        }
        // На macOS `netstat -ib` с Link-строкой: Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes
        if let (Ok(ibytes), Ok(obytes)) = (cols[6].parse::<u64>(), cols[9].parse::<u64>()) {
            let c = TunByteCounters { rx_bytes: ibytes, tx_bytes: obytes };
            if !needle.is_empty() && name == needle {
                return Some(c);
            }
            if fallback.is_none() && (ibytes > 0 || obytes > 0) {
                fallback = Some(c);
            }
        }
    }
    fallback
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn read_tun_counters(_interface_name: &str) -> Option<TunByteCounters> {
    None
}
