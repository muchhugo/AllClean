//! Stroke icons drawn in the style of Lucide (ISC, see NOTICE), tinted by text color.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Alert,
    AppDashed,
    ArrowDownCircle,
    Check,
    FileLarge,
    Folder,
    Gauge,
    Globe,
    Hammer,
    History,
    Loader,
    Lock,
    Minus,
    Plus,
    Search,
    Settings,
    Shield,
    Sparkles,
    Square,
    Trash,
    Type,
    X,
}

#[cfg(test)]
pub const ALL: [Icon; 22] = [
    Icon::Alert,
    Icon::AppDashed,
    Icon::ArrowDownCircle,
    Icon::Check,
    Icon::FileLarge,
    Icon::Folder,
    Icon::Gauge,
    Icon::Globe,
    Icon::Hammer,
    Icon::History,
    Icon::Loader,
    Icon::Lock,
    Icon::Minus,
    Icon::Plus,
    Icon::Search,
    Icon::Settings,
    Icon::Shield,
    Icon::Sparkles,
    Icon::Square,
    Icon::Trash,
    Icon::Type,
    Icon::X,
];

impl Icon {
    pub fn path(self) -> &'static str {
        match self {
            Icon::Alert => "icons/alert.svg",
            Icon::AppDashed => "icons/app-dashed.svg",
            Icon::ArrowDownCircle => "icons/arrow-down-circle.svg",
            Icon::Check => "icons/check.svg",
            Icon::FileLarge => "icons/file-large.svg",
            Icon::Folder => "icons/folder.svg",
            Icon::Gauge => "icons/gauge.svg",
            Icon::Globe => "icons/globe.svg",
            Icon::Hammer => "icons/hammer.svg",
            Icon::History => "icons/history.svg",
            Icon::Loader => "icons/loader.svg",
            Icon::Lock => "icons/lock.svg",
            Icon::Minus => "icons/minus.svg",
            Icon::Plus => "icons/plus.svg",
            Icon::Search => "icons/search.svg",
            Icon::Settings => "icons/settings.svg",
            Icon::Shield => "icons/shield.svg",
            Icon::Sparkles => "icons/sparkles.svg",
            Icon::Square => "icons/square.svg",
            Icon::Trash => "icons/trash.svg",
            Icon::Type => "icons/type.svg",
            Icon::X => "icons/x.svg",
        }
    }
}
