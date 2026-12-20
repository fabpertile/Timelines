//! Timecode: frame rates, drop-frame counting and parsing.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rate {
    pub label: &'static str,
    /// Real frames per second.
    pub fps: f64,
    /// Nominal (counting) frames per second.
    pub nominal: u32,
    pub drop: bool,
}

pub const RATES: &[Rate] = &[
    Rate { label: "23.976", fps: 24000.0 / 1001.0, nominal: 24, drop: false },
    Rate { label: "24", fps: 24.0, nominal: 24, drop: false },
    Rate { label: "25", fps: 25.0, nominal: 25, drop: false },
    Rate { label: "29.97 NDF", fps: 30000.0 / 1001.0, nominal: 30, drop: false },
    Rate { label: "29.97 DF", fps: 30000.0 / 1001.0, nominal: 30, drop: true },
    Rate { label: "30", fps: 30.0, nominal: 30, drop: false },
    Rate { label: "50", fps: 50.0, nominal: 50, drop: false },
    Rate { label: "59.94 NDF", fps: 60000.0 / 1001.0, nominal: 60, drop: false },
    Rate { label: "59.94 DF", fps: 60000.0 / 1001.0, nominal: 60, drop: true },
    Rate { label: "60", fps: 60.0, nominal: 60, drop: false },
];

/// The listed rate that matches a timecode track's counting rate, drop flag and edit rate.
pub fn rate_for(nominal: u16, drop: bool, edit_rate: f64) -> usize {
    let pulled = (edit_rate - nominal as f64).abs() > 0.01 && (edit_rate * 1.001 - nominal as f64).abs() < 0.01;
    RATES
        .iter()
        .position(|r| r.nominal == nominal as u32 && r.drop == drop && ((r.fps - r.nominal as f64).abs() > 0.01) == (pulled || drop))
        .or_else(|| RATES.iter().position(|r| r.nominal == nominal as u32 && r.drop == drop))
        .unwrap_or(2)
}

/// Frame count to HH:MM:SS:FF (";" before frames for drop frame).
pub fn frames_to_tc(mut n: i64, r: &Rate) -> String {
    let neg = n < 0;
    n = n.abs();
    let nom = r.nominal as i64;
    if r.drop {
        let drop = (nom / 15) as i64; // 2 at 30, 4 at 60
        let per10 = nom * 600 - drop * 9;
        let per1 = nom * 60 - drop;
        let d = n / per10;
        let m = n % per10;
        n += drop * 9 * d + if m > drop { drop * ((m - drop) / per1) } else { 0 };
    }
    let f = n % nom;
    let s = (n / nom) % 60;
    let mi = (n / (nom * 60)) % 60;
    let h = (n / (nom * 3600)) % 24;
    format!("{}{h:02}:{mi:02}:{s:02}{}{f:02}", if neg { "-" } else { "" }, if r.drop { ';' } else { ':' })
}

pub fn tc_to_frames(h: i64, m: i64, s: i64, f: i64, r: &Rate) -> i64 {
    let nom = r.nominal as i64;
    let mut n = ((h * 60 + m) * 60 + s) * nom + f;
    if r.drop {
        let drop = nom / 15;
        let total_min = h * 60 + m;
        n -= drop * (total_min - total_min / 10);
    }
    n
}

/// Parses "HH:MM:SS:FF" (any of : ; . as separators, or 8 digits).
pub fn parse(s: &str, r: &Rate) -> Option<i64> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    let parts: Vec<i64> = if s.contains([':', ';', '.']) {
        s.split([':', ';', '.']).map(|p| p.trim().parse().ok()).collect::<Option<Vec<_>>>()?
    } else if digits.len() == 8 {
        (0..4).map(|i| digits[i * 2..i * 2 + 2].parse().unwrap()).collect()
    } else {
        return None;
    };
    if parts.len() != 4 || parts[1] > 59 || parts[2] > 59 || parts[3] >= r.nominal as i64 {
        return None;
    }
    Some(tc_to_frames(parts[0], parts[1], parts[2], parts[3], r))
}

/// Timecode at `secs` into the timeline, given the start frame count.
pub fn at(secs: f64, start: i64, r: &Rate) -> String {
    frames_to_tc(start + (secs * r.fps + 1e-6).floor() as i64, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_frame() {
        let df = &RATES[4];
        assert_eq!(frames_to_tc(1800, df), "00:01:00;02");
        assert_eq!(frames_to_tc(17982, df), "00:10:00;00");
        assert_eq!(parse("00:01:00;02", df), Some(1800));
        assert_eq!(parse("01:00:00:00", &RATES[2]), Some(90000));
        assert_eq!(frames_to_tc(90000, &RATES[2]), "01:00:00:00");
    }
}
