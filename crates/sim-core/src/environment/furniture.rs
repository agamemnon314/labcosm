use crate::catalog::{FootprintSize, expand_footprint_cells};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FurnitureKind {
    Chair,
    Stool,
    Worktable,
    Counter,
    Display,
    Whiteboard,
    Cart,
    Cabinet,
    Bin,
    Console,
}

impl FurnitureKind {
    pub const ALL: [Self; 10] = [
        Self::Chair,
        Self::Stool,
        Self::Worktable,
        Self::Counter,
        Self::Display,
        Self::Whiteboard,
        Self::Cart,
        Self::Cabinet,
        Self::Bin,
        Self::Console,
    ];

    pub const fn label_cn(self) -> &'static str {
        match self {
            Self::Chair => "靠背转椅",
            Self::Stool => "实验凳",
            Self::Worktable => "不锈钢工作桌",
            Self::Counter => "沿墙地柜",
            Self::Display => "教学显示屏",
            Self::Whiteboard => "移动白板",
            Self::Cart => "器具推车",
            Self::Cabinet => "高柜",
            Self::Bin => "收集桶",
            Self::Console => "操作台",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Furnishing {
    pub kind: FurnitureKind,
    pub pos: GridPos,
    #[serde(default, skip_serializing_if = "FootprintSize::is_default")]
    pub size: FootprintSize,
}

impl Furnishing {
    pub fn cells(&self) -> impl Iterator<Item = GridPos> {
        expand_footprint_cells(self.pos, self.size)
    }
}
