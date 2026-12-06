#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lut {
    #[default]
    Gray,
    GrayInverted,
    Red,
    Green,
    Blue,
    Cyan,
    Magenta,
    Yellow,
    Fire,
    Ice,
    Custom([[u8; 3]; 256]),
}

impl Lut {
    pub const ALL: [Self; 10] = [
        Self::Gray,
        Self::GrayInverted,
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Cyan,
        Self::Magenta,
        Self::Yellow,
        Self::Fire,
        Self::Ice,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Gray => "灰度",
            Self::GrayInverted => "反相灰度",
            Self::Red => "红色",
            Self::Green => "绿色",
            Self::Blue => "蓝色",
            Self::Cyan => "青色",
            Self::Magenta => "洋红",
            Self::Yellow => "黄色",
            Self::Fire => "火焰",
            Self::Ice => "冰色",
            Self::Custom(_) => "自定义颜色表",
        }
    }

    pub fn color(&self, value: u8) -> [u8; 3] {
        match self {
            Self::Gray => [value, value, value],
            Self::GrayInverted => [255 - value; 3],
            Self::Red => [value, 0, 0],
            Self::Green => [0, value, 0],
            Self::Blue => [0, 0, value],
            Self::Cyan => [0, value, value],
            Self::Magenta => [value, 0, value],
            Self::Yellow => [value, value, 0],
            Self::Fire => interpolate(value, &FIRE),
            Self::Ice => interpolate(value, &ICE),
            Self::Custom(colors) => colors[value as usize],
        }
    }

    pub fn from_colors(colors: [[u8; 3]; 256]) -> Self {
        Self::ALL
            .into_iter()
            .find(|candidate| (0..=255).all(|v| candidate.color(v) == colors[v as usize]))
            .unwrap_or(Self::Custom(colors))
    }

    pub fn inverted(&self) -> Self {
        Self::from_colors(std::array::from_fn(|i| self.color(255 - i as u8)))
    }

    pub fn is_inverted(&self) -> bool {
        let brightness = |i| self.color(i).into_iter().map(u16::from).sum::<u16>();
        !(1..255).any(|i| brightness(i - 1) < brightness(i))
    }
}

fn interpolate(value: u8, colors: &[[u8; 3]; 32]) -> [u8; 3] {
    let index = value as usize / 8;
    let next = (index + 1).min(31);
    let fraction = f64::from(value % 8) / 8.0;
    std::array::from_fn(|channel| {
        ((1.0 - fraction) * f64::from(colors[index][channel])
            + fraction * f64::from(colors[next][channel])) as u8
    })
}

const FIRE: [[u8; 3]; 32] = [
    [0, 0, 0],
    [0, 0, 61],
    [1, 0, 96],
    [25, 0, 130],
    [49, 0, 165],
    [73, 0, 192],
    [98, 0, 220],
    [122, 0, 227],
    [146, 0, 210],
    [162, 0, 181],
    [173, 0, 151],
    [184, 0, 122],
    [195, 0, 93],
    [207, 14, 64],
    [217, 35, 35],
    [229, 57, 5],
    [240, 79, 0],
    [252, 101, 0],
    [255, 117, 0],
    [255, 133, 0],
    [255, 147, 0],
    [255, 161, 0],
    [255, 175, 0],
    [255, 190, 0],
    [255, 205, 0],
    [255, 219, 0],
    [255, 234, 0],
    [255, 248, 35],
    [255, 255, 98],
    [255, 255, 160],
    [255, 255, 223],
    [255, 255, 255],
];
const ICE: [[u8; 3]; 32] = [
    [0, 156, 140],
    [0, 165, 147],
    [0, 176, 158],
    [0, 184, 166],
    [0, 190, 170],
    [0, 196, 176],
    [19, 193, 209],
    [29, 184, 220],
    [50, 171, 234],
    [48, 162, 225],
    [79, 146, 236],
    [112, 125, 246],
    [134, 107, 250],
    [158, 93, 251],
    [186, 81, 250],
    [201, 87, 250],
    [217, 92, 245],
    [229, 97, 230],
    [242, 95, 230],
    [250, 93, 222],
    [250, 93, 202],
    [250, 90, 180],
    [250, 85, 163],
    [251, 69, 142],
    [250, 64, 123],
    [250, 54, 114],
    [250, 47, 106],
    [250, 35, 94],
    [251, 19, 84],
    [251, 0, 64],
    [243, 4, 26],
    [230, 0, 27],
];
