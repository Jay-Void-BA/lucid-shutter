use std::f32::consts::{FRAC_PI_2, PI, TAU};

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

use crate::blueprint::{
    AnomalyKind, ChunkBlueprint, ChunkCoord, DoorMask, NonEuclideanEffect, PropKind, PropSpec,
    RoomTheme,
};
use crate::narrative::{Language, SubjectArchive};
use crate::Difficulty;

const SEMANTIC_PLAQUES_EN: &[(&str, &str)] = &[
    (
        "SOMNA-LABS POOL DEPTH: -4.2M (UPWARD)",
        "Negative pool depth pointing upward defies physics",
    ),
    (
        "SECTOR 3.5 — DO NOT COUNT THE CEILING TILES",
        "Fractional floor and uncanny dream directive",
    ),
    (
        "CALIBRATION DATE: TUESDAY, FEBRUARY 30",
        "February 30 does not exist in reality",
    ),
    (
        "EMERGENCY EXIT: ALWAYS DIRECTLY BEHIND YOU",
        "Self-referential exit sign impossible in real buildings",
    ),
    (
        "NOTICE: GRAVITY MAINTENANCE AT 25:00",
        "25:00 timestamp and scheduled gravity maintenance",
    ),
    (
        "ROOM 404: FOUR CORNERS, THREE WALLS",
        "Geometric contradiction printed on plaque",
    ),
    (
        "POOL WATER TEMPERATURE: COMPLETELY DRY",
        "Water cannot have a temperature of dry",
    ),
    (
        "STAIRS OUT OF ORDER — PLEASE FALL UPWARD",
        "Sign instructs subjects to fall upward",
    ),
    (
        "SUBJECT REMINDER: YOUR SHADOW IS OPTIONAL",
        "Clinical waiver dismissing basic optics",
    ),
];

const SEMANTIC_PLAQUES_ZH: &[(&str, &str)] = &[
    (
        "SOMNA-LABS 水深：-4.2 米（向上）",
        "负水深且标注向上，违背常识",
    ),
    (
        "3.5 层走廊 —— 严禁清点吊顶瓷砖数量",
        "不存在的小数楼层与梦境规则警告",
    ),
    ("校准日期：星期二 2 月 30 日", "现实中不存在 2 月 30 日"),
    ("紧急出口：始终位于您的正后方", "自相矛盾的非欧出口标识"),
    (
        "公告：重力系统将于 25:00 例行维护",
        "不存在的 25:00 与荒诞重力维护",
    ),
    (
        "404 室说明：本房间包含四个墙角与三面墙",
        "几何逻辑矛盾的门牌说明",
    ),
    ("泳池水温监测：绝对干燥", "水温不可能是“干燥”"),
    ("楼梯故障 —— 请受试者自行向上坠落", "违背重力的荒诞安全指引"),
    (
        "疗程提示：受试者的影子属于可选渲染项",
        "暴露模拟本质的荒诞告示",
    ),
];

const NORMAL_PLAQUES_EN: &[&str] = &[
    "SOMNA-LABS — QUIET THERAPY ZONE",
    "POOL DECK B — NO RUNNING",
    "LEVEL 0 CORRIDOR — AUTHORIZED STAFF ONLY",
    "OBSERVATION WING 04 — KEEP CALM",
    "CALIBRATION HALL — FOLLOW FLOOR ARROWS",
    "WATER FILTRATION ACTIVE — 26 C",
];

const NORMAL_PLAQUES_ZH: &[&str] = &[
    "SOMNA-LABS —— 静音校准疗程区",
    "B 区池廊 —— 地面湿滑请勿奔跑",
    "0 层回廊 —— 仅限设施校准人员通行",
    "04 号观察翼 —— 请保持呼吸平稳",
    "校准通道 —— 沿指示方向前进",
    "循环水过滤运行中 —— 水温 26℃",
];

const TERMINAL_LOGS_EN: &[&str] = &[
    "LOG #039: Subject claimed chairs moved when blinking. Increased fog density +12%.",
    "LOG #041: Drywall breach in Sector 2. Subject reached maintenance conduits. Archived.",
    "SYS_ERR: Memory snapshot #042 diverges from baseline patient file by 14.8%.",
    "MEMO: Remind A.R.I.A. not to tell iterations how many predecessors failed.",
];

const TERMINAL_LOGS_ZH: &[&str] = &[
    "日志 #039：受试者声称眨眼时椅子移动了。已将雾气浓度上调 12%。",
    "日志 #041：2 区石膏墙剥落，受试者闯入维护通道。已执行归档收容。",
    "系统异常：内存快照 #042 与原始病历基线偏差已达 14.8%。",
    "内部备忘：提醒 A.R.I.A. 切勿向当前迭代透露此前已有 41 次失败记录。",
];

const AMBIENT_NOTES_EN: &[&str] = &[
    "Warm chlorine mist drifts across spotless ceramic tiles.",
    "An endless 60Hz fluorescent ballast buzz presses against your ears.",
    "Damp yellow carpet muffles every footstep in the labyrinth.",
    "Behind the clinical plaster, faint server fans hum in the dark.",
    "Shallow pool water ripples even though no air is moving.",
];

const AMBIENT_NOTES_ZH: &[&str] = &[
    "温热的氯气薄雾正掠过一尘不染的白色瓷砖。",
    "无尽的 60Hz 荧光灯镇流器嗡鸣紧贴耳膜回荡。",
    "潮湿发黄的商用霉味地毯吞没了你的每一步脚步声。",
    "洁白石膏墙的背后，隐约传来机房风扇低沉的轰鸣。",
    "明明毫无微风，浅池里的水面却仍在微微荡漾。",
];

fn hash_coord(seed: u64, coord: ChunkCoord, salt: u64) -> u64 {
    let mut h = seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (coord.x as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = h.rotate_left(27).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= (coord.z as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h ^ (h >> 31)
}

/// Generate a rich Backrooms / Poolrooms / SOMNA-LABS chunk offline with heightened search
/// difficulty (decoys, hidden placements, act-driven backstage peeling, and Non-Euclidean traps).
pub fn generate_procedural_chunk(
    coord: ChunkCoord,
    seed: u64,
    difficulty: Difficulty,
    act: u8,
    lang: Language,
    archive: &SubjectArchive,
) -> ChunkBlueprint {
    let mut rng = StdRng::seed_from_u64(hash_coord(seed, coord, 1 + act as u64 * 13));
    let is_origin = coord.x == 0 && coord.z == 0;

    let theme = if is_origin {
        RoomTheme::Poolroom
    } else {
        pick_act_theme(&mut rng, act)
    };

    let doors = if is_origin {
        DoorMask::default()
    } else {
        let mut mask = DoorMask {
            north: rng.gen_bool(0.78),
            south: rng.gen_bool(0.78),
            east: rng.gen_bool(0.74),
            west: rng.gen_bool(0.74),
        };
        if !mask.north && !mask.south {
            mask.north = true;
            mask.south = true;
        }
        if !mask.east && !mask.west {
            mask.east = true;
        }
        mask
    };

    let light_rgb = match theme {
        RoomTheme::Poolroom => [0.86, 0.97, 1.0],
        RoomTheme::FluorescentHall => [1.0, 0.94, 0.72],
        RoomTheme::Stairwell => [0.84, 0.88, 0.94],
        RoomTheme::OfficeLobby => [0.94, 0.97, 0.92],
        RoomTheme::CheckeredAtrium => [0.98, 0.95, 0.88],
        RoomTheme::FogCourtyard => [0.84, 0.93, 0.96],
        RoomTheme::BackstageMaintenance => [0.98, 0.80, 0.54],
        RoomTheme::ServerCore => [0.96, 0.42, 0.42],
    };

    let mut props = Vec::new();
    let mut non_euclidean = NonEuclideanEffect::None;

    // Backrooms / Poolrooms structural pillars & alcoves that create sightline occlusion!
    let pillar_positions = if theme == RoomTheme::Poolroom {
        vec![[-4.65, 0.0, -4.65], [4.65, 0.0, 4.65]]
    } else if theme == RoomTheme::FluorescentHall {
        vec![
            [rng.gen_range(-3.8..-2.2), 0.0, rng.gen_range(-3.8..-2.2)],
            [rng.gen_range(2.2..3.8), 0.0, rng.gen_range(2.0..3.8)],
        ]
    } else {
        vec![[rng.gen_range(-3.8..-2.3), 0.0, rng.gen_range(-3.8..-2.3)]]
    };
    for (i, pos) in pillar_positions.into_iter().enumerate() {
        props.push(PropSpec {
            id: format!("pillar_{}_{}_{i}", coord.x, coord.z),
            kind: PropKind::Pillar,
            pos,
            rot_y: 0.0,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });
    }

    props.push(PropSpec {
        id: format!("light_{}_{}", coord.x, coord.z),
        kind: PropKind::CeilingLight,
        pos: [0.0, 3.62, 0.0],
        rot_y: 0.0,
        scale: 1.0,
        text: None,
        anomaly: AnomalyKind::None,
        flaw_hint: None,
    });

    if is_origin {
        let welcome = match lang {
            Language::Chinese => "SOMNA-LABS 00 号池厅 —— 举起相机检查环境，按 T 键可回应 A.R.I.A.",
            Language::English => {
                "SOMNA-LABS POOL SUITE 00 — RAISE CAMERA TO INSPECT, PRESS T TO REPLY TO A.R.I.A."
            }
        };
        props.push(PropSpec {
            id: "origin_plaque".to_string(),
            kind: PropKind::Plaque,
            pos: [3.7, 1.75, -5.72],
            rot_y: 0.0,
            scale: 1.0,
            text: Some(welcome.to_string()),
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });
        props.push(PropSpec {
            id: "origin_ladder".to_string(),
            kind: PropKind::PoolLadder,
            pos: [-3.92, 0.0, 2.0],
            rot_y: FRAC_PI_2,
            scale: 1.0,
            text: None,
            anomaly: AnomalyKind::None,
            flaw_hint: None,
        });
    } else {
        // Spawn believable NORMAL decoy props so offline searching requires genuine observation!
        let normal_plaques = match lang {
            Language::Chinese => NORMAL_PLAQUES_ZH,
            Language::English => NORMAL_PLAQUES_EN,
        };
        if rng.gen_bool(0.65) {
            let txt = normal_plaques[rng.gen_range(0..normal_plaques.len())];
            props.push(PropSpec {
                id: format!("sign_{}_{}", coord.x, coord.z),
                kind: PropKind::Plaque,
                pos: [-3.7, 1.75, -5.72],
                rot_y: 0.0,
                scale: 1.0,
                text: Some(txt.to_string()),
                anomaly: AnomalyKind::None,
                flaw_hint: None,
            });
        }
        // Normal clockwise clock decoy (~35% chance) so players must actually watch hand direction!
        if rng.gen_bool(0.35) {
            props.push(PropSpec {
                id: format!("decoy_clock_{}_{}", coord.x, coord.z),
                kind: PropKind::WallClock,
                pos: [-3.7, 2.35, 5.72],
                rot_y: PI,
                scale: 1.0,
                text: None,
                anomaly: AnomalyKind::None,
                flaw_hint: None,
            });
        }

        // Theme-specific rich environmental storytelling props
        match theme {
            RoomTheme::BackstageMaintenance | RoomTheme::ServerCore => {
                let logs = match lang {
                    Language::Chinese => TERMINAL_LOGS_ZH,
                    Language::English => TERMINAL_LOGS_EN,
                };
                props.push(PropSpec {
                    id: format!("term_{}_{}", coord.x, coord.z),
                    kind: PropKind::Terminal,
                    pos: [3.2, 0.0, -2.6],
                    rot_y: -0.6,
                    scale: 1.0,
                    text: Some(logs[rng.gen_range(0..logs.len())].to_string()),
                    anomaly: AnomalyKind::None,
                    flaw_hint: None,
                });
                props.push(PropSpec {
                    id: format!("rack_{}_{}", coord.x, coord.z),
                    kind: PropKind::ServerRack,
                    pos: [-3.4, 0.0, 2.4],
                    rot_y: FRAC_PI_2,
                    scale: 1.0,
                    text: None,
                    anomaly: AnomalyKind::None,
                    flaw_hint: None,
                });
                // Previous subject scrawled graffiti (including player's own archived #042!)
                let note_idx = (coord.x.unsigned_abs() + coord.z.unsigned_abs()) as usize;
                props.push(PropSpec {
                    id: format!("graffiti_{}_{}", coord.x, coord.z),
                    kind: PropKind::Graffiti,
                    pos: [3.7, 1.55, 5.72],
                    rot_y: PI,
                    scale: 1.0,
                    text: Some(archive.note_for(note_idx, lang)),
                    anomaly: AnomalyKind::None,
                    flaw_hint: None,
                });
            }
            RoomTheme::Poolroom => {
                props.push(PropSpec {
                    id: format!("ladder_{}_{}", coord.x, coord.z),
                    kind: PropKind::PoolLadder,
                    pos: [3.92, 0.0, rng.gen_range(-2.2..2.2)],
                    rot_y: -FRAC_PI_2,
                    scale: 1.0,
                    text: None,
                    anomaly: AnomalyKind::None,
                    flaw_hint: None,
                });
            }
            RoomTheme::OfficeLobby => {
                props.push(PropSpec {
                    id: format!("desk_{}_{}", coord.x, coord.z),
                    kind: PropKind::Desk,
                    pos: [2.4, 0.0, 2.1],
                    rot_y: 0.3,
                    scale: 1.0,
                    text: None,
                    anomaly: AnomalyKind::None,
                    flaw_hint: None,
                });
            }
            _ => {
                // Place decor in the SW quadrant, strictly clear of NW & SE pillars and Level 0 partition.
                props.push(PropSpec {
                    id: format!("decor_{}_{}", coord.x, coord.z),
                    kind: if rng.gen_bool(0.5) {
                        PropKind::Chair
                    } else {
                        PropKind::PlantPot
                    },
                    pos: [rng.gen_range(-3.8..-2.2), 0.0, rng.gen_range(2.2..3.8)],
                    rot_y: rng.gen_range(0.0..TAU),
                    scale: 1.0,
                    text: None,
                    anomaly: AnomalyKind::None,
                    flaw_hint: None,
                });
            }
        }

        // Act 2+ occasional predecessor graffiti tucked in dark corners of normal rooms too!
        if act >= 2
            && !matches!(
                theme,
                RoomTheme::BackstageMaintenance | RoomTheme::ServerCore
            )
            && rng.gen_bool(0.32)
        {
            let idx = (coord.x.unsigned_abs() * 3 + coord.z.unsigned_abs()) as usize;
            props.push(PropSpec {
                id: format!("corner_note_{}_{}", coord.x, coord.z),
                kind: PropKind::Graffiti,
                pos: [-3.7, 1.45, 5.72],
                rot_y: PI,
                scale: 0.9,
                text: Some(archive.note_for(idx, lang)),
                anomaly: AnomalyKind::None,
                flaw_hint: None,
            });
        }

        // Heightened offline search difficulty: flaws appear in fewer rooms & tuck into corners/alcoves!
        let flaw_chance = match difficulty {
            Difficulty::Lucid => 0.54,
            Difficulty::Liminal => 0.42,
            Difficulty::Abyss => 0.32,
        };
        if rng.gen_bool(flaw_chance) {
            let (flaw_prop, ne_effect) =
                spawn_flaw_prop(&mut rng, coord, theme, difficulty, act, lang);
            non_euclidean = ne_effect;
            props.push(flaw_prop);
        }
    }

    let notes = match lang {
        Language::Chinese => AMBIENT_NOTES_ZH,
        Language::English => AMBIENT_NOTES_EN,
    };
    let ambient_note = notes[rng.gen_range(0..notes.len())].to_string();
    let mut bp = ChunkBlueprint {
        theme,
        doors,
        light_rgb,
        fog_density: match difficulty {
            Difficulty::Lucid => 0.036,
            Difficulty::Liminal => 0.048,
            Difficulty::Abyss => 0.062,
        },
        ambient_note,
        non_euclidean,
        props,
    };
    bp.sanitize();
    bp
}

fn pick_act_theme(rng: &mut StdRng, act: u8) -> RoomTheme {
    let roll: f32 = rng.gen();
    match act {
        0 | 1 => {
            if roll < 0.38 {
                RoomTheme::Poolroom
            } else if roll < 0.72 {
                RoomTheme::FluorescentHall
            } else if roll < 0.88 {
                RoomTheme::OfficeLobby
            } else {
                RoomTheme::CheckeredAtrium
            }
        }
        2 | 3 => {
            if roll < 0.32 {
                RoomTheme::BackstageMaintenance
            } else if roll < 0.56 {
                RoomTheme::FluorescentHall
            } else if roll < 0.78 {
                RoomTheme::Poolroom
            } else if roll < 0.90 {
                RoomTheme::Stairwell
            } else {
                RoomTheme::FogCourtyard
            }
        }
        _ => {
            if roll < 0.34 {
                RoomTheme::ServerCore
            } else if roll < 0.62 {
                RoomTheme::BackstageMaintenance
            } else if roll < 0.82 {
                RoomTheme::FluorescentHall
            } else {
                RoomTheme::Poolroom
            }
        }
    }
}

fn spawn_flaw_prop(
    rng: &mut StdRng,
    coord: ChunkCoord,
    theme: RoomTheme,
    difficulty: Difficulty,
    act: u8,
    lang: Language,
) -> (PropSpec, NonEuclideanEffect) {
    let zh = lang == Language::Chinese;
    let is_pool = theme == RoomTheme::Poolroom;
    let roll: f32 = rng.gen();
    let semantic_cut = match difficulty {
        Difficulty::Lucid => 0.25,
        Difficulty::Liminal => 0.36,
        Difficulty::Abyss => 0.48,
    };

    if roll < semantic_cut {
        let table = match lang {
            Language::Chinese => SEMANTIC_PLAQUES_ZH,
            Language::English => SEMANTIC_PLAQUES_EN,
        };
        let (text, hint) = table[rng.gen_range(0..table.len())];
        // Mount plaques flush against solid wall panels (clear of +-1.7m doorways).
        let wall_pick = rng.gen_range(0..3);
        let (pos, rot_y) = match wall_pick {
            0 => ([3.7, 1.75, -5.72], 0.0),
            1 => ([5.72, 1.75, 3.7], -FRAC_PI_2),
            _ => ([-5.72, 1.75, -3.7], FRAC_PI_2),
        };
        return (
            PropSpec {
                id: format!("flaw_plaque_{}_{}", coord.x, coord.z),
                kind: PropKind::Plaque,
                pos,
                rot_y,
                scale: 1.0,
                text: Some(text.to_string()),
                anomaly: AnomalyKind::SemanticPlaque,
                flaw_hint: Some(hint.to_string()),
            },
            NonEuclideanEffect::None,
        );
    }

    // Include eerie Non-Euclidean & Superliminal spatial flaws (more frequent from Act 1 onward!).
    let max_pick = if act >= 1 { 9 } else { 7 };
    let pick = rng.gen_range(0..max_pick);
    match pick {
        0 => (
            PropSpec {
                id: format!("flaw_float_{}_{}", coord.x, coord.z),
                kind: PropKind::Chair,
                pos: if is_pool {
                    [-4.65, 1.65, 2.8]
                } else {
                    [rng.gen_range(-1.2..1.2), 1.65, rng.gen_range(2.6..3.8)]
                },
                rot_y: 0.7,
                scale: 1.0,
                text: None,
                anomaly: AnomalyKind::FloatingGravity,
                flaw_hint: Some(if zh {
                    "椅子违背重力悬停在半空中".to_string()
                } else {
                    "Chair hovers in mid-air against gravity".to_string()
                }),
            },
            NonEuclideanEffect::None,
        ),
        1 => (
            // Poolroom: aligned along Z on unobstructed west walkway (X [-5.57,-4.07], Z [1.78,4.86]).
            // Other themes: centered along X in north bay, clear of Terminal, ServerRack & pillars.
            PropSpec {
                id: format!("flaw_stairs_{}_{}", coord.x, coord.z),
                kind: PropKind::Staircase,
                pos: if is_pool {
                    [-4.82, 0.0, 3.35]
                } else {
                    [-0.2, 0.0, -3.6]
                },
                rot_y: if is_pool { 0.0 } else { FRAC_PI_2 },
                scale: 1.0,
                text: None,
                anomaly: AnomalyKind::CeilingStaircase,
                flaw_hint: Some(if zh {
                    "楼梯笔直通向封死的混凝土天花板".to_string()
                } else {
                    "Staircase climbs straight into a solid concrete ceiling".to_string()
                }),
            },
            NonEuclideanEffect::None,
        ),
        2 => (
            PropSpec {
                id: format!("flaw_clock_{}_{}", coord.x, coord.z),
                kind: PropKind::WallClock,
                pos: [3.7, 2.45, -5.72],
                rot_y: 0.0,
                scale: 0.95,
                text: None,
                anomaly: AnomalyKind::BackwardsClock,
                flaw_hint: Some(if zh {
                    "挂钟指针正悄无声息地逆时针倒转".to_string()
                } else {
                    "Wall clock hand quietly spins counter-clockwise".to_string()
                }),
            },
            NonEuclideanEffect::None,
        ),
        3 => (
            PropSpec {
                id: format!("flaw_inverted_{}_{}", coord.x, coord.z),
                kind: PropKind::Desk,
                pos: if is_pool {
                    [-4.82, 0.85, -2.5]
                } else {
                    [0.0, 0.85, 3.4]
                },
                rot_y: if is_pool { FRAC_PI_2 } else { 0.2 },
                scale: 1.0,
                text: None,
                anomaly: AnomalyKind::UpsideDownProp,
                flaw_hint: Some(if zh {
                    "设施办公桌完全上下颠倒地立在地面上".to_string()
                } else {
                    "Facility desk rests completely upside-down".to_string()
                }),
            },
            NonEuclideanEffect::None,
        ),
        4 => (
            PropSpec {
                id: format!("flaw_shadow_{}_{}", coord.x, coord.z),
                kind: PropKind::Pillar,
                pos: if is_pool {
                    [4.65, 0.0, -4.65]
                } else {
                    [0.8, 0.0, -3.2]
                },
                rot_y: 0.0,
                scale: 1.0,
                text: None,
                anomaly: AnomalyKind::InvertedShadow,
                flaw_hint: Some(if zh {
                    "柱子的阴影朝向光源方向反向拉长".to_string()
                } else {
                    "Pillar casts a dark shadow straight toward the light".to_string()
                }),
            },
            NonEuclideanEffect::None,
        ),
        5 => (
            // Gaze-locked weeping chair that silently creeps closer whenever you look away!
            PropSpec {
                id: format!("flaw_weeping_{}_{}", coord.x, coord.z),
                kind: PropKind::Chair,
                pos: if is_pool {
                    [4.65, 0.0, -2.6]
                } else {
                    [0.0, 0.0, -2.6]
                },
                rot_y: 0.0,
                scale: 1.05,
                text: None,
                anomaly: AnomalyKind::WeepingShift,
                flaw_hint: Some(if zh {
                    "每次移开视线时，椅子都在悄然逼近".to_string()
                } else {
                    "Chair silently moved closer whenever you looked away".to_string()
                }),
            },
            NonEuclideanEffect::None,
        ),
        6 => (
            // Superliminal-inspired gaze-locked perspective scale distortion!
            PropSpec {
                id: format!("flaw_scale_{}_{}", coord.x, coord.z),
                kind: PropKind::Chair,
                pos: if is_pool {
                    [-4.65, 0.0, 0.4]
                } else {
                    [-0.4, 0.0, -2.8]
                },
                rot_y: 0.5,
                scale: 1.85,
                text: None,
                anomaly: AnomalyKind::ImpossibleScale,
                flaw_hint: Some(if zh {
                    "移开视线后物体在巨型与微缩比例间违常跳变".to_string()
                } else {
                    "Object warps between giant and miniature whenever you look away".to_string()
                }),
            },
            NonEuclideanEffect::BreathingStretch,
        ),
        7 => (
            // Non-Euclidean infinite hallway loop!
            PropSpec {
                id: format!("flaw_loop_{}_{}", coord.x, coord.z),
                kind: PropKind::DoorFrame,
                pos: if is_pool {
                    [0.0, 0.0, -4.55]
                } else {
                    [0.0, 0.0, -2.6]
                },
                rot_y: 0.0,
                scale: 1.0,
                text: Some(if zh {
                    "循环回廊 —— 门框空间首尾闭合".to_string()
                } else {
                    "LOOP CORRIDOR — THRESHOLD REPEATS".to_string()
                }),
                anomaly: AnomalyKind::SpatialLoop,
                flaw_hint: Some(if zh {
                    "非欧空间折叠让这段走廊不断回环".to_string()
                } else {
                    "Non-Euclidean spatial loop bends this corridor back on itself".to_string()
                }),
            },
            NonEuclideanEffect::LoopCorridor,
        ),
        _ => (
            // Subtle Escher gravity tilt + breathing ceiling stretch!
            PropSpec {
                id: format!("flaw_escher_{}_{}", coord.x, coord.z),
                kind: PropKind::ExitSign,
                pos: [0.0, 3.30, -5.70],
                rot_y: 0.0,
                scale: 1.0,
                text: Some(if zh {
                    "重力地平线偏移 +6.5°".to_string()
                } else {
                    "HORIZON DRIFT +6.5 DEG".to_string()
                }),
                anomaly: AnomalyKind::EscherTilt,
                flaw_hint: Some(if zh {
                    "房间内重力地平线与陈设发生违常倾斜".to_string()
                } else {
                    "Room horizon and furnishings tilt off true vertical gravity".to_string()
                }),
            },
            if rng.gen_bool(0.5) {
                NonEuclideanEffect::EscherTilt
            } else {
                NonEuclideanEffect::BreathingStretch
            },
        ),
    }
}

/// Apply an out-of-sight Non-Euclidean rewrite (prop insertion OR jarring room-theme swap!).
pub fn mutate_chunk_behind_back(
    blueprint: &ChunkBlueprint,
    coord: ChunkCoord,
    mutation_index: u32,
    seed: u64,
    act: u8,
    lang: Language,
    archive: &SubjectArchive,
) -> (ChunkBlueprint, String) {
    let zh = lang == Language::Chinese;
    let mut rng = StdRng::seed_from_u64(hash_coord(seed, coord, 100 + mutation_index as u64));
    let mut next = blueprint.clone();
    let mode = rng.gen_range(0..4);
    let is_pool = next.theme == RoomTheme::Poolroom;

    // Ensure pushing the mutation prop never gets silently truncated at the 16-prop cap.
    while next.props.len() >= 16 {
        if let Some(pos) = next
            .props
            .iter()
            .position(|p| !p.anomaly.is_flaw() && p.kind != PropKind::CeilingLight)
        {
            next.props.remove(pos);
        } else {
            next.props.pop();
        }
    }

    let summary = match mode {
        0 => {
            // Keep freestanding doorway clear of Level 0 partition wall, Poolroom basin, and flaw_loop.
            let pos = if is_pool {
                [0.0, 0.0, 4.55]
            } else {
                [rng.gen_range(-1.8..1.8), 0.0, -1.8]
            };
            next.props.push(PropSpec {
                id: format!("shift_door_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::DoorFrame,
                pos,
                rot_y: if is_pool { 0.0 } else { rng.gen_range(0.0..PI) },
                scale: 1.05,
                text: Some(if zh {
                    "凭空出现的独立门框".to_string()
                } else {
                    "IMPOSSIBLE FREESTANDING DOORWAY".to_string()
                }),
                anomaly: AnomalyKind::NonEuclideanShift,
                flaw_hint: Some(if zh {
                    "背对期间房间里凭空多出一扇独立门框".to_string()
                } else {
                    "Freestanding doorway appeared behind your back".to_string()
                }),
            });
            if zh {
                "你背后凭空多出了一扇独立门框。".to_string()
            } else {
                "A freestanding doorway materialized behind you.".to_string()
            }
        }
        1 => {
            // Full Non-Euclidean Theme Swap! Remove stale pool ladders from old theme.
            next.theme = if act >= 3 {
                RoomTheme::ServerCore
            } else {
                RoomTheme::BackstageMaintenance
            };
            next.props.retain(|p| p.kind != PropKind::PoolLadder);
            next.light_rgb = [0.98, 0.56, 0.50];
            next.non_euclidean = NonEuclideanEffect::BreathingStretch;
            next.props.push(PropSpec {
                id: format!("shift_swap_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::Graffiti,
                pos: [-3.7, 1.65, 5.72],
                rot_y: PI,
                scale: 1.1,
                text: Some(archive.note_for(mutation_index as usize, lang)),
                anomaly: AnomalyKind::NonEuclideanShift,
                flaw_hint: Some(if zh {
                    "身后的整间房在你转身时突变为后台维护通道".to_string()
                } else {
                    "Entire room behind you transformed into backstage maintenance".to_string()
                }),
            });
            if zh {
                "你刚刚离开的房间在背后发生了整室异变。".to_string()
            } else {
                "The room you just left transformed behind your back.".to_string()
            }
        }
        2 => {
            let pos = if is_pool {
                [4.55, 0.0, 0.4]
            } else {
                [2.6, 0.0, -1.6]
            };
            next.props.push(PropSpec {
                id: format!("shift_weeping_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::Chair,
                pos,
                rot_y: PI,
                scale: 1.05,
                text: None,
                anomaly: AnomalyKind::WeepingShift,
                flaw_hint: Some(if zh {
                    "椅子趁你移开视线时悄悄尾随并挡在通道旁".to_string()
                } else {
                    "Chair followed you out of view and blocked the hall".to_string()
                }),
            });
            if zh {
                "身后传来某种家具拖过地面的摩擦声。".to_string()
            } else {
                "Something dragged across the floor behind you.".to_string()
            }
        }
        _ => {
            next.non_euclidean = NonEuclideanEffect::EscherTilt;
            next.props.push(PropSpec {
                id: format!("shift_exit_{}_{}_{}", coord.x, coord.z, mutation_index),
                kind: PropKind::ExitSign,
                pos: [0.0, 3.30, 5.70],
                rot_y: PI,
                scale: 1.1,
                text: Some(if zh {
                    "出口标识在你移开视线时发生了移位".to_string()
                } else {
                    "EXIT MOVED WHILE YOU LOOKED AWAY".to_string()
                }),
                anomaly: AnomalyKind::NonEuclideanShift,
                flaw_hint: Some(if zh {
                    "身后房间重力轴倾斜，出口标识凭空移位".to_string()
                } else {
                    "Room tilted and exit sign relocated behind you".to_string()
                }),
            });
            if zh {
                "身后的房间似乎偏离了原本的重力轴。".to_string()
            } else {
                "The room behind you subtly tilted off its axis.".to_string()
            }
        }
    };

    next.sanitize();
    (next, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_chunk_has_all_doors_open() {
        let arch = SubjectArchive::default();
        let bp = generate_procedural_chunk(
            ChunkCoord::new(0, 0),
            42,
            Difficulty::Liminal,
            0,
            Language::Chinese,
            &arch,
        );
        assert!(bp.doors.north && bp.doors.south && bp.doors.east && bp.doors.west);
        assert_eq!(bp.theme, RoomTheme::Poolroom);
    }

    #[test]
    fn mutation_plants_non_euclidean_shift() {
        let arch = SubjectArchive::default();
        let base = generate_procedural_chunk(
            ChunkCoord::new(1, 0),
            7,
            Difficulty::Liminal,
            2,
            Language::English,
            &arch,
        );
        let (mutated, desc) = mutate_chunk_behind_back(
            &base,
            ChunkCoord::new(1, 0),
            1,
            7,
            2,
            Language::English,
            &arch,
        );
        assert!(!desc.is_empty());
        let has_shift = mutated.props.iter().any(|p| p.anomaly.is_non_euclidean());
        assert!(has_shift);
    }
}
