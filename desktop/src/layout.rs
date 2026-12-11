#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layout {
    Narrow,
    Medium,
    Wide,
}

impl Layout {
    pub fn at(width: f32) -> Self {
        if width >= 1200.0 {
            Self::Wide
        } else if width >= 900.0 {
            Self::Medium
        } else {
            Self::Narrow
        }
    }

    pub fn narrow(self) -> bool {
        self == Self::Narrow
    }

    pub fn sidebar(self, expanded: bool) -> u32 {
        match self {
            Self::Narrow if !expanded => 48,
            Self::Narrow | Self::Medium => 176,
            Self::Wide => 240,
        }
    }

    pub fn padding(self) -> u16 {
        match self {
            Self::Narrow => 10,
            Self::Medium => 16,
            Self::Wide => 24,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_logical_width_and_leaves_room_at_target_sizes() {
        for (width, expected) in [
            (640, Layout::Narrow),
            (800, Layout::Narrow),
            (899, Layout::Narrow),
            (900, Layout::Medium),
            (960, Layout::Medium),
            (1199, Layout::Medium),
            (1200, Layout::Wide),
            (1280, Layout::Wide),
            (1920, Layout::Wide),
        ] {
            let layout = Layout::at(width as f32);
            assert_eq!(layout, expected);
            assert!(width - layout.sidebar(false) - u32::from(layout.padding()) * 2 > 500);
        }
        assert_eq!(Layout::Narrow.sidebar(true), 176);
        assert_eq!(Layout::Wide.sidebar(false), 240);
    }
}
