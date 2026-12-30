/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Debug settings the game's own developers left in, switched on by a plain
//! text file ("cheats.txt", one name per line) in the user data folder.
use std::sync::OnceLock;

pub fn enabled(name: &str) -> bool {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    LIST.get_or_init(|| {
        let p = crate::paths::user_data_base_path().join("cheats.txt");
        let l: Vec<String> = std::fs::read_to_string(p)
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        log!("Cheats: {:?}", l);
        l
    })
    .iter()
    .any(|x| x == name)
}

/// Pretend values for things stored in the save file.
pub fn save_value(key: &str) -> Option<&'static str> {
    if key == "completed_tutorial" && enabled("skip_tutorial") {
        return Some("1");
    }
    if key.starts_with("Disney.Cars2AppMATes.") && enabled("items_unlocked") {
        return Some("unlocked");
    }
    None
}

/// Small changes to the game's own code. Each one names the instruction it
/// expects to find, so another version of the game is left alone.
pub fn patch(mem: &mut crate::mem::Mem) {
    let patches: &[(&str, u32, u32, u32)] = &[
        // The list of bought products normally comes from the save file. Use
        // the product's own name (minus "Disney.Cars2AppMATes.") as its title,
        // which makes the game treat every product as bought.
        ("items_unlocked", 0x675908, 0xebffac2b, 0xe2800015),
    ];
    for &(name, addr, old, new) in patches {
        let ptr = crate::mem::MutPtr::<u32>::from_bits(addr);
        let found = mem.read(ptr.cast_const());
        if enabled(name) && found == old {
            mem.write(ptr, new);
        } else {
            log!("Not patching {}: {:#x}", name, found);
        }
    }
}

/// Fixes that are always on.
pub fn fix(mem: &mut crate::mem::Mem) {
    gone_bundles(mem);
    // Once a car has been lifted, the toy detector refuses fingers that are
    // further apart than a toy's feet. Fingers are all anyone has now.
    let ptr = crate::mem::MutPtr::<u16>::from_bits(0xe93ee0);
    if mem.read(ptr.cast_const()) == 0xd456 {
        mem.write(ptr, 0xe056);
    } else {
        log!("Distance check not patched: {:#x}", mem.read(ptr.cast_const()));
    }
}

/// Leaving a shop throws away the horn sounds. If one was still being loaded,
/// the game asks a bundle that is gone for its contents and gives up entirely.
/// Make that answer "nothing" instead, which the game handles.
fn gone_bundles(mem: &mut crate::mem::Mem) {
    // AssetBundle_CUSTOM_Load
    let start = crate::mem::MutPtr::<u32>::from_bits(0x94eaf4);
    if mem.read(start.cast_const()) != 0xe3540000 {
        log!("Bundle check not patched");
        return;
    }
    let code = [
        0xe28d0010u32, // add r0, sp, #0x10
        0xeb000217,    // bl GetPtr
        0xe1b06000,    // movs r6, r0
        0x0a000010,    // beq (return null)
        0xe1a0500d,    // mov r5, sp
    ];
    for (i, word) in code.into_iter().enumerate() {
        mem.write(start + i as u32, word);
    }
}

/// Friendly names for the titles made by [patch].
pub fn title(s: &str) -> Option<&'static str> {
    Some(match s {
        "HolleyVirtualToy" => "Holley Shiftwell",
        "TokyoMaterVirtualToy" => "Tokyo Mater",
        "FillmoreVirtualToy" => "Fillmore",
        "LuigiVirtualToy" => "Luigi",
        "LightningDragonVirtualToy" => "Dragon Lightning",
        "KabutoVirtualToy" => "Kabuto",
        "RodVirtualToy" => "Rod Redline",
        "MaterVirtualToy" => "Mater",
        "FrancescoVirtualToy" => "Francesco",
        "ShuVirtualToy" => "Shu Todoroki",
        "FinnVirtualToy" => "Finn McMissile",
        "LightningVirtualToy" => "Lightning McQueen",
        "SpaceEscape" => "Space Escape",
        _ => return None,
    })
}
