use crate::core::settings::DefaultValue;
use crate::core::settings::colors::COLOR_NAMES;
use crate::core::settings::def::{ItemDef, NodeDef, always_active};
use crate::core::{ParamDef, ParamKind};

pub mod background_colors;
pub mod foreground_colors;
pub mod interface;
pub mod layout;

use self::background_colors::NODE_BGCOLORS;
use self::foreground_colors::NODE_FGCOLORS;
use self::interface::NODE_INTERFACE;
use self::layout::NODE_LAYOUT;

pub static P_ACCENT: ParamDef = ParamDef {
    key: "accent",
    label: "Accent color",
    description: "Accent color of the interface.",
    kind: ParamKind::Color(COLOR_NAMES),
    active: always_active,
    default: DefaultValue::EnumIndex(6), // Cyan
};

static P_SELECTED_TAB_COLOR: ParamDef = ParamDef {
    key: "selected_tab_color",
    label: "Selected tab color",
    description: "The color of the selected tab in the tab menu.",
    kind: ParamKind::Color(COLOR_NAMES),
    active: always_active,
    default: DefaultValue::EnumIndex(2), // Green
};

const APPEARANCE_CHILDREN: &[ItemDef] = &[
    ItemDef::Param(&P_ACCENT),
    ItemDef::Param(&P_SELECTED_TAB_COLOR),
    ItemDef::Group(&NODE_LAYOUT),
    ItemDef::Group(&NODE_INTERFACE),
    ItemDef::Group(&NODE_FGCOLORS),
    ItemDef::Group(&NODE_BGCOLORS),
];

pub static NODE_APPEARANCE: NodeDef = NodeDef {
    key: "appearance",
    label: "Appearance",
    active: always_active,
    children: APPEARANCE_CHILDREN,
};
