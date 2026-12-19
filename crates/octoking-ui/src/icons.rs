use std::collections::HashMap;

use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use octoking_core::IconId;

#[derive(Default)]
pub struct IconCache {
    textures: HashMap<(IconId, u8), TextureHandle>,
}

impl IconCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&mut self, ctx: &egui::Context, id: IconId, size: u8) -> &TextureHandle {
        let key = (id, if size >= 24 { 32 } else { 16 });
        self.textures.entry(key).or_insert_with(|| {
            let rgba = render_pixel_icon(id, key.1);
            let image = ColorImage::from_rgba_unmultiplied([key.1 as usize, key.1 as usize], &rgba);
            ctx.load_texture(
                format!("octoking_icon_{id:?}_{}", key.1),
                image,
                TextureOptions::NEAREST,
            )
        })
    }

    pub fn show(&mut self, ui: &mut egui::Ui, id: IconId, size: f32) -> egui::Response {
        let tex_size = if size >= 24.0 { 32 } else { 16 };
        let tex = self.get(ui.ctx(), id, tex_size);
        let sized = egui::load::SizedTexture::new(tex.id(), egui::vec2(size, size));
        ui.add(egui::Image::from_texture(sized))
    }
}

fn render_pixel_icon(id: IconId, size: u8) -> Vec<u8> {
    let base16 = draw_16x16(id);
    if size == 16 {
        return base16;
    }
    upscale_2x_nearest(&base16, 16, 16)
}

fn upscale_2x_nearest(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * 2 * h * 2 * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            let px = &src[idx..idx + 4];
            for dy in 0..2 {
                for dx in 0..2 {
                    let dst = ((y * 2 + dy) * (w * 2) + (x * 2 + dx)) * 4;
                    out[dst..dst + 4].copy_from_slice(px);
                }
            }
        }
    }
    out
}

fn draw_16x16(id: IconId) -> Vec<u8> {
    let art: [&str; 16] = match id {
        IconId::Octopus => [
            "......GGGG......",
            ".....GYYYYG.....",
            "....KKKKKKKK....",
            "...KPPPPPPPPK...",
            "..KPPPPPPPPPPK..",
            "..KPWWKPPKWWPK..",
            "..KPWBKPPKBWPK..",
            "..KPPPPPPPPPPK..",
            "...KPPKKKKPPK...",
            "....KKKKKKKK....",
            "..KKP.KPPK.PKK..",
            ".KPP..KPPK..PPK.",
            ".KP..KP..PK..PK.",
            "..K..K....K..K..",
            "................",
            "................",
        ],
        IconId::Notepad => [
            "..K.K.K.K.K.K...",
            "..KKKKKKKKKKK...",
            ".KBBBBBBBBBBBK..",
            ".KWWWWWWWWWWWK..",
            ".KWLLLLLLLLWWK..",
            ".KWWWWWWWWWWWK..",
            ".KWLLLLLLLYYYK..",
            ".KWWWWWWWYYBYY..",
            ".KWLLLLLYYBYK...",
            ".KWWWWWYYBYK....",
            ".KWLLLYYBYK.....",
            ".KWWWKKBYK......",
            ".KWWWKYYK.......",
            ".KWWWWWWWK......",
            "..KKKKKKKK......",
            "................",
        ],
        IconId::Paint => [
            "....KKKKKKKK....",
            "..KKWWWWWWWWKK..",
            ".KWWWRRWWGGWWWK.",
            ".KWWRRRWWGGGWWK.",
            ".KWWWWWWWWWWBBK.",
            ".KWWYYYYWWWWBBK.",
            ".KWYYYYYWWKKWWK.",
            ".KWWWWWWWWKOOOK.",
            ".KWWPPWWWWKOOOK.",
            "..KKWWWWWKK..KK.",
            "....KKKKK..KK...",
            "..........KYYK..",
            ".........KYYK...",
            "........KCCK....",
            ".......KCCK.....",
            ".......KKK......",
        ],
        IconId::Search => [
            "....KKKKKK......",
            "..KKCCCCCCKK....",
            ".KCCWWWWCCCCK...",
            ".KCWWCCCCCCCK...",
            ".KCCCCCCCCCCK...",
            ".KCCCCCCCCCCK...",
            "..KKCCCCCCKK....",
            "....KKKKKKK.....",
            ".........KKK....",
            "..........KYYK..",
            "...........KYYK.",
            "............KYYK",
            ".............KKK",
            "................",
            "................",
            "................",
        ],
        IconId::Calculator => [
            "..KKKKKKKKKKKK..",
            ".KSSSSSSSSSSSSK.",
            ".KSKKKKKKKKKKSK.",
            ".KSKGGGGGGGGKSK.",
            ".KSKKKKKKKKKKSK.",
            ".KSSSSSSSSSSSSK.",
            ".KSWWKSWWKSWWKS.",
            ".KSKKKSKKKSKKKS.",
            ".KSWWKSWWKSWWKS.",
            ".KSKKKSKKKSKKKS.",
            ".KSWWKSWWKSRRKS.",
            ".KSKKKSKKKSRRKS.",
            ".KSWWKSWWKSBBKS.",
            ".KSSSSSSSSSSSSK.",
            "..KKKKKKKKKKKK..",
            "................",
        ],
        IconId::Explorer => [
            ".KKKKKKKKKKKKKK.",
            ".KBBBBBBBBBBBBK.",
            ".KSSSSSSSSSSSSK.",
            ".KSKKKKSWWWWWWK.",
            ".KSKYYKSWLLLLWK.",
            ".KSKKKKKWWWWWWK.",
            ".KSKKKKSWLLLLWK.",
            ".KSKYYKSWWWWWWK.",
            ".KSKKKKKWLLLLWK.",
            ".KSKKKKSWWWWWWK.",
            ".KSKYYKSWLLLLWK.",
            ".KSKKKKKWWWWWWK.",
            ".KSSSSSSSSSSSSK.",
            ".KKKKKKKKKKKKKK.",
            "................",
            "................",
        ],
        IconId::Sound => [
            "................",
            ".......KK...K...",
            "......KSK..KC...",
            "....KKSSK.KCK.K.",
            "..KKSSSSK.KCKCK.",
            ".KSSSSSSK..KCKC.",
            ".KSSWWSSK.K.KCK.",
            ".KSSWWSSK.KCKCK.",
            ".KSSSSSSK..KCKC.",
            "..KKSSSSK.KCK.K.",
            "....KKSSK.KCK...",
            "......KSK..KC...",
            ".......KK...K...",
            "................",
            "................",
            "................",
        ],
        IconId::ImageViewer => [
            ".KKKKKKKKKKKKKK.",
            ".KSSSSSSSSSSSSK.",
            ".KSKKKKKKKKKKSK.",
            ".KSKCCCCCCCCKSK.",
            ".KSKCCYYCCCCKSK.",
            ".KSKCYYYYCCCKSK.",
            ".KSKCCYYCGGGKSK.",
            ".KSKCCCGGGGCKSK.",
            ".KSKCGGGGGGCKSK.",
            ".KSKGGGGGGGGKSK.",
            ".KSKBBBBBBBBKSK.",
            ".KSKKKKKKKKKKSK.",
            ".KSSSSSSSSSSSSK.",
            ".KKKKKKKKKKKKKK.",
            "................",
            "................",
        ],
        IconId::Archive => [
            "..KKKKKKKKKKKK..",
            ".KYYYYYYYYYYYYK.",
            ".KYYYYKWWKYYYYK.",
            ".KYYYYKKKKYYYYK.",
            ".KOOOOOKKOOOOOK.",
            ".KYYYYKWWKYYYYK.",
            ".KYYYYKKKKYYYYK.",
            ".KYYYYKWWKYYYYK.",
            ".KYYYYKKKKYYYYK.",
            ".KYYYYKSSKYYYYK.",
            ".KYYYYKSSKYYYYK.",
            ".KYYYYKKKKYYYYK.",
            ".KOOOOOOOOOOOOK.",
            "..KKKKKKKKKKKK..",
            "................",
            "................",
        ],
        IconId::Player => [
            "..KKKKKKKKKKKK..",
            ".KLLLLLLLLLLLLK.",
            ".KLKKKKKKKKKKDK.",
            ".KLKGGGGGGGGKDK.",
            ".KLKGYYGGYYGKDK.",
            ".KLKKKKKKKKKKDK.",
            ".KLKSSSSSSSSKDK.",
            ".KLKSKKSSKKSKDK.",
            ".KLKSKKKSKKSKDK.",
            ".KLKSKKKKSKSKDK.",
            ".KLKSKKKSKKSKDK.",
            ".KLKSKKSSKKSKDK.",
            ".KDDDDDDDDDDDDK.",
            "..KKKKKKKKKKKK..",
            "................",
            "................",
        ],
        IconId::Programs => [
            "......KKKK......",
            "......KGGK......",
            "......KGGK......",
            "...KKKKGGKKKK...",
            "....KGGGGGGK....",
            ".....KGGGGK.....",
            "......KGGK......",
            ".......KK.......",
            ".KKKKKKKKKKKKKK.",
            ".KYYYYYKKYYYYYK.",
            ".KYYYYYKKYYYYYK.",
            ".KYYYYYYYYYYYYK.",
            ".KOOOOOOOOOOOOK.",
            ".KKKKKKKKKKKKKK.",
            "................",
            "................",
        ],
        IconId::Minesweeper => [
            "..........KKKK..",
            ".........KRRRRK.",
            ".........KRRRRRK",
            ".....K...KRRRRK.",
            "..K..K...K..KK..",
            "...KKKKKKK.K....",
            "...KKWKKKKKK....",
            "..KKWWKKKKKKK...",
            ".KKKKKKKKKKKKK..",
            ".KKKKKKLLKKKKK..",
            "..KKKKKKKKKKK...",
            "...KKKLLKKKK....",
            "..K..KKKKK..K...",
            ".....K...K......",
            ".....K..........",
            "................",
        ],
        IconId::Solitaire => [
            ".KKKKKKK........",
            ".KBBBBBK.KKKKKK.",
            ".KBWWWBKKWWWWWWK",
            ".KBWBWBKWRRWRRWK",
            ".KBWWWBKRRRRRRRK",
            ".KBWBWBKRRRRRRRK",
            ".KBWWWBKWRRRRRWK",
            ".KBWBWBKWWRRRWWK",
            ".KBWWWBKWWWRWWWK",
            ".KBWBWBKWWWWWWWK",
            ".KBWWWBKWWWWWWWK",
            ".KBBBBBKWWWWWWWK",
            ".KKKKKKKWWWWWWWK",
            ".......KWWWWWWWK",
            "........KKKKKKK.",
            "................",
        ],
        IconId::Sudoku => [
            ".KKKKKKKKKKKKKK.",
            ".KWWWKBWWKWWBWK.",
            ".KWBWKKWWKWWBWK.",
            ".KWWWKWKWKWBBWK.",
            ".KKKKKKKKKKKKKK.",
            ".KWWWKBBWKWWKWK.",
            ".KWWWKWWWKWWKWK.",
            ".KWBWKWKWKWWKWK.",
            ".KKKKKKKKKKKKKK.",
            ".KBBWKWWWKWWKWK.",
            ".KWKWKWWWKWWBWK.",
            ".KWWWKWWBKWWKWK.",
            ".KKKKKKKKKKKKKK.",
            "................",
            "................",
            "................",
        ],
        IconId::Puzzles => [
            ".....KKKK.......",
            "....KYYYYK......",
            "....KYYYYK......",
            ".KKKKKKKKKKKK...",
            ".KYYYYYYYYYYK...",
            ".KYYWYYYYYYYK...",
            ".KYYYYYYYYYKK...",
            ".KYYYYYYYYK.....",
            ".KYYYYYYYYK.....",
            ".KYYYYYYYYYKK...",
            ".KYYYYYYYYYYK...",
            ".KOOOOOOOOOOK...",
            ".KKKKKKKKKKKK...",
            "................",
            "................",
            "................",
        ],
        IconId::Chess => [
            ".....KKKKK......",
            "....KYYYYKK.....",
            "...KPPPPPPSK....",
            "..KPPWPPPPPPK...",
            "..KPPPPPPPPPK...",
            "..KKKPPPPPPK....",
            "....KPPPPPPK....",
            "...KPPPPPPPK....",
            "...KPPPPPPLK....",
            "..KPPPPPPPLK....",
            "..KPPPPPPPLK....",
            "..KKKKKKKKKK....",
            ".KSSSSSSSSSSK...",
            ".KLLLLLLLLLLK...",
            ".KKKKKKKKKKKK...",
            "................",
        ],
        IconId::Reader => [
            "................",
            "................",
            "..KKKKK..KKKKK..",
            ".KWWWWWSKWWWWWK.",
            "KPWLLLWSKWWYOWPK",
            "KPWWWWWSKWWYOWPK",
            "KPWLLLWSKWWYOWPK",
            "KPWWWWWSKWWYOWPK",
            "KPWLLLWSKWWYOWPK",
            "KPWSSSWSKWWYOWPK",
            "KPWWWWWSKWWYOWPK",
            "KPPPPPPKKPPYOPPK",
            "KPPPPPPKKPPYOPPK",
            ".KKKKKKKKKKYOKK.",
            "..........KYOK..",
            "..........K..K..",
        ],
        IconId::Credits => [
            ".......KK.......",
            "......KYYK......",
            "......KYYK......",
            "..KKKKYYYYKKKK..",
            ".KYYYYYYYYYYYYK.",
            "..KYYYYYYYYYYK..",
            "...KYYYYYYYYK...",
            "....KYYYYYYK....",
            "...KYYYYYYYYK...",
            "..KYYYKKKKYYYK..",
            "..KYYK....KYYK..",
            ".KYYK......KYYK.",
            ".KKK........KKK.",
            "................",
            "................",
            "................",
        ],
        IconId::Folder => [
            "................",
            "..KKKKK.........",
            ".KYYYYYK........",
            ".KYYYYYYKKKKKK..",
            ".KYYYYYYYYYYYYK.",
            ".KGGGGGGGGGGGGK.",
            ".KYYYYYYYYYYYYK.",
            ".KYYYYYYYYYYYYK.",
            ".KYYYYYYYYYYYYK.",
            ".KYYYYYYYYYYYYK.",
            ".KYYYYYYYYYYYYK.",
            ".KYYYYYYYYYYYYK.",
            "..KKKKKKKKKKKK..",
            "................",
            "................",
            "................",
        ],
        IconId::File => [
            "..KKKKKKKK......",
            ".KWWWWWWWWKK....",
            ".KWWWWWWWWKWK...",
            ".KWWLLLLWWKKKK..",
            ".KWWWWWWWWWWWK..",
            ".KWWLLLLLLLLWK..",
            ".KWWWWWWWWWWWK..",
            ".KWWLLLLLLLLWK..",
            ".KWWWWWWWWWWWK..",
            ".KWWLLLLLLLLWK..",
            ".KWWWWWWWWWWWK..",
            ".KWWLLLLWWWWW...",
            ".KWWWWWWWWWWWK..",
            "..KKKKKKKKKKKK..",
            "................",
            "................",
        ],
    };

    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for row in art {
        for ch in row.chars().take(16) {
            let color = match ch {
                'K' => Color32::from_rgb(0x10, 0x10, 0x10),
                'W' => Color32::from_rgb(0xFF, 0xFF, 0xFF),
                'S' => Color32::from_rgb(0xC0, 0xC0, 0xC0),
                'P' => Color32::from_rgb(0x7B, 0x3F, 0xB8),
                'B' => Color32::from_rgb(0x00, 0x48, 0xB8),
                'C' => Color32::from_rgb(0x70, 0xD0, 0xF8),
                'L' => Color32::from_rgb(0x70, 0x80, 0x90),
                'Y' => Color32::from_rgb(0xF8, 0xD0, 0x38),
                'G' => Color32::from_rgb(0x38, 0xB8, 0x58),
                'R' => Color32::from_rgb(0xD8, 0x30, 0x30),
                'O' => Color32::from_rgb(0xE8, 0x88, 0x20),
                _ => Color32::TRANSPARENT,
            };
            rgba.extend_from_slice(&[color.r(), color.g(), color.b(), color.a()]);
        }
    }
    rgba
}
