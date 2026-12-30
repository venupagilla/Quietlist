use chrono::Local;

/// Task priority level stored as an integer in SQLite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Priority {
    #[default]
    None = 0,
    Low = 1,
    Medium = 2,
    High = 3,
}

impl Priority {
    pub fn from_i32(value: i32) -> Self {
        match value {
            1 => Self::Low,
            2 => Self::Medium,
            3 => Self::High,
            _ => Self::None,
        }
    }

    pub fn as_i32(self) -> i32 {
        self as i32
    }

    /// Cycle through priority flags.
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Low,
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No priority",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
        }
    }
}

/// Appearance theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Auto,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn from_str_value(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// Card glass opacity preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OpacityPreset {
    Subtle,
    #[default]
    Frosted,
    Solid,
}

impl OpacityPreset {
    pub fn from_str_value(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "subtle" => Self::Subtle,
            "solid" => Self::Solid,
            _ => Self::Frosted,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Subtle => "subtle",
            Self::Frosted => "frosted",
            Self::Solid => "solid",
        }
    }

    pub fn alpha(self, is_dark: bool) -> u8 {
        match (self, is_dark) {
            (Self::Subtle, true) => 136,
            (Self::Frosted, true) => 196,
            (Self::Solid, true) => 242,
            (Self::Subtle, false) => 152,
            (Self::Frosted, false) => 208,
            (Self::Solid, false) => 246,
        }
    }
}

/// Widget size preset (horizontal pill proportions matching the reference card).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidgetSize {
    Compact,
    #[default]
    Regular,
    Tall,
}

impl WidgetSize {
    pub fn from_str_value(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "compact" => Self::Compact,
            "tall" => Self::Tall,
            _ => Self::Regular,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Regular => "regular",
            Self::Tall => "tall",
        }
    }

    pub fn dimensions(self) -> [f32; 2] {
        match self {
            Self::Compact => [376.0, 168.0],
            Self::Regular => [420.0, 190.0],
            Self::Tall => [468.0, 240.0],
        }
    }
}

/// A single to-do item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub completed: bool,
    pub priority: Priority,
    /// ISO date string (`YYYY-MM-DD`).
    pub due_date: Option<String>,
    /// Optional scheduled time or range (e.g. `"9:00 AM - 9:30 AM"` or `"2:30 PM"`).
    pub scheduled_time: Option<String>,
    pub sort_order: i64,
    pub archived: bool,
    pub created_at: String,
    pub completed_at: Option<String>,
}

/// Summary progress metrics for a set of tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub completed: usize,
    pub total: usize,
}

impl Progress {
    #[cfg(test)]
    pub fn new(completed: usize, total: usize) -> Self {
        Self { completed, total }
    }

    /// Computes completion progress for a slice of tasks.
    pub fn from_tasks(tasks: &[Task]) -> Self {
        let total = tasks.len();
        let completed = tasks.iter().filter(|t| t.completed).count();
        Self { completed, total }
    }
}

/// Persisted widget window preferences.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppSettings {
    pub pos_x: Option<f32>,
    pub pos_y: Option<f32>,
    pub locked: bool,
    pub theme: ThemeMode,
    pub opacity: OpacityPreset,
    pub size: WidgetSize,
    pub rollover: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            pos_x: None,
            pos_y: None,
            locked: false,
            theme: ThemeMode::Auto,
            opacity: OpacityPreset::Frosted,
            size: WidgetSize::Regular,
            rollover: true,
        }
    }
}

/// Returns today's local calendar date formatted as `YYYY-MM-DD`.
pub fn today_iso() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// Returns the current local timestamp formatted as RFC-3339-like string.
pub fn now_timestamp() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Parsed result of quick-add input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQuickAdd {
    pub title: String,
    pub priority: Priority,
    pub scheduled_time: Option<String>,
}

/// Parses inline priority tags (`!high`, `!med`, `!low`) and optional time tokens
/// (`@9:30`, `@10am`, `9:00-9:30`, `2pm-3:30pm`) from quick-add input.
pub fn parse_quick_add(input: &str, fallback_priority: Priority) -> ParsedQuickAdd {
    let mut detected_priority: Option<Priority> = None;
    let mut detected_time: Option<String> = None;
    let mut words = Vec::new();

    for token in input.split_whitespace() {
        let lower = token.to_ascii_lowercase();
        let prio = match lower.as_str() {
            "!high" | "!h" | "!p1" => Some(Priority::High),
            "!med" | "!medium" | "!m" | "!p2" => Some(Priority::Medium),
            "!low" | "!l" | "!p3" => Some(Priority::Low),
            "!none" => Some(Priority::None),
            _ => None,
        };
        if let Some(p) = prio {
            detected_priority = Some(p);
            continue;
        }

        if detected_time.is_none() {
            if let Some(formatted) = parse_time_token(&lower) {
                detected_time = Some(formatted);
                continue;
            }
        }

        words.push(token);
    }

    ParsedQuickAdd {
        title: words.join(" "),
        priority: detected_priority.unwrap_or(fallback_priority),
        scheduled_time: detected_time,
    }
}

fn parse_time_token(token: &str) -> Option<String> {
    let explicit_at = token.starts_with('@');
    let raw = token.strip_prefix('@').unwrap_or(token);

    // Handle range like `9:00-9:30` or `2pm-3:30pm`
    if let Some((start_raw, end_raw)) = raw.split_once('-') {
        let start = parse_single_time(start_raw, true)?;
        let end = parse_single_time(end_raw, true)?;
        return Some(format!("{start} - {end}"));
    }

    // Single time requires either `@` prefix, `:`, or `am`/`pm` suffix to avoid matching plain numbers.
    let has_marker = explicit_at || raw.contains(':') || raw.ends_with("am") || raw.ends_with("pm");
    if !has_marker {
        return None;
    }
    parse_single_time(raw, false)
}

fn parse_single_time(raw: &str, allow_bare_hour: bool) -> Option<String> {
    let (digits, meridiem) = if let Some(s) = raw.strip_suffix("am") {
        (s, Some("AM"))
    } else if let Some(s) = raw.strip_suffix("pm") {
        (s, Some("PM"))
    } else {
        (raw, None)
    };

    let (hour_str, min_str) = if let Some((h, m)) = digits.split_once(':') {
        (h, m)
    } else if allow_bare_hour || meridiem.is_some() {
        (digits, "00")
    } else {
        return None;
    };

    let hour: u32 = hour_str.parse().ok()?;
    let min: u32 = min_str.parse().ok()?;
    if min >= 60 {
        return None;
    }

    if let Some(mer) = meridiem {
        if !(1..=12).contains(&hour) {
            return None;
        }
        Some(format!("{hour}:{min:02} {mer}"))
    } else if hour < 24 {
        let (h12, mer) = match hour {
            0 => (12, "AM"),
            1..=11 => (hour, "AM"),
            12 => (12, "PM"),
            _ => (hour - 12, "PM"),
        };
        Some(format!("{h12}:{min:02} {mer}"))
    } else {
        None
    }
}
