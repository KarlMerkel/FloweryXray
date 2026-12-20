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
fn utf16_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(not(windows))]
pub fn read_tun_counters(_interface_name: &str) -> Option<TunByteCounters> {
    None
}
