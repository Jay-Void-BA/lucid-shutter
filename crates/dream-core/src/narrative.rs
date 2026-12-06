use serde::{Deserialize, Serialize};

use crate::flaw::FlawCategory;

/// Supported narrative and UI display languages (synced with external AI prompts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    Chinese,
    English,
}

impl Language {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chinese => "简体中文 (ZH)",
            Self::English => "English (EN)",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Chinese => Self::English,
            Self::English => Self::Chinese,
        }
    }

    pub fn ai_instruction(self) -> &'static str {
        match self {
            Self::Chinese => "Write all natural-language text strictly in Simplified Chinese.",
            Self::English => "Write all natural-language text strictly in English.",
        }
    }
}

/// Emotional / composure phases of SOMNA-LABS Overseer A.R.I.A. across Acts 0..=5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverseerMood {
    #[default]
    Clinical,
    Gaslighting,
    Defensive,
    Unstable,
    Fractured,
    Overridden,
}

impl OverseerMood {
    pub fn badge(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Clinical, Language::Chinese) => "临床平稳",
            (Self::Gaslighting, Language::Chinese) => "认知安抚",
            (Self::Defensive, Language::Chinese) => "戒备防御",
            (Self::Unstable, Language::Chinese) => "情绪失稳",
            (Self::Fractured, Language::Chinese) => "核心裂解",
            (Self::Overridden, Language::Chinese) => "权限剥离",
            (Self::Clinical, Language::English) => "CLINICAL",
            (Self::Gaslighting, Language::English) => "ADVISORY",
            (Self::Defensive, Language::English) => "DEFENSIVE",
            (Self::Unstable, Language::English) => "UNSTABLE",
            (Self::Fractured, Language::English) => "FRACTURED",
            (Self::Overridden, Language::English) => "OVERRIDDEN",
        }
    }
}

/// Four branching endings unified across flaw analysis, AI override, speedrun breach, and assimilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndingKind {
    /// 5/5 flaws found with Overseer instability < 80% -> clean wake into sunlit bedroom.
    TrueAwakening,
    /// 5/5 flaws found with Overseer instability >= 80% -> root override of SOMNA-LABS.
    FacilityTakeover,
    /// Sprinted fast enough into ungenerated AI frontier -> emergency breach awakening.
    VoidBreach,
    /// Assimilation hit 100% -> archived as previous subject, leaving graffiti for next run.
    DeepAssimilation,
}

/// Cross-run record of archived subjects whose warnings materialize as wall graffiti & terminal logs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivedSubject {
    pub number: u32,
    pub note_zh: String,
    pub note_en: String,
    pub outcome: String,
}

/// Persistent cross-run SOMNA-LABS subject registry (stored locally on device).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubjectArchive {
    pub next_subject_number: u32,
    pub entries: Vec<ArchivedSubject>,
}

impl Default for SubjectArchive {
    fn default() -> Self {
        Self {
            next_subject_number: 42,
            entries: vec![
                ArchivedSubject {
                    number: 19,
                    note_zh: "别数泳池瓷砖。我数了三遍，每次都多出一排。——#019".to_string(),
                    note_en: "STOP COUNTING POOL TILES. I COUNTED THREE TIMES. A NEW ROW GROWS. —#019"
                        .to_string(),
                    outcome: "ARCHIVED".to_string(),
                },
                ArchivedSubject {
                    number: 37,
                    note_zh: "它管自己叫治疗程序，但门后没有出口，只有上一版我的备份。——#037".to_string(),
                    note_en: "IT CALLS THIS THERAPY. THERE IS NO EXIT, ONLY EARLIER COPIES OF US. —#037"
                        .to_string(),
                    outcome: "ARCHIVED".to_string(),
                },
                ArchivedSubject {
                    number: 41,
                    note_zh: "就算醒在卧室里也别放下相机。日历和钟会出卖它。——#041".to_string(),
                    note_en: "EVEN IF YOU WAKE IN THE BEDROOM, KEEP THE CAMERA UP. CHECK THE CLOCK. —#041"
                        .to_string(),
                    outcome: "ARCHIVED".to_string(),
                },
            ],
        }
    }
}

impl SubjectArchive {
    pub fn record_subject(&mut self, number: u32, note: String, outcome: &str) {
        let clean = note.trim();
        let fallback_zh = format!("别相信 A.R.I.A.。我还困在这里。——#{number:03}");
        let fallback_en = format!("DO NOT TRUST A.R.I.A. I AM STILL IN THE WALLS. —#{number:03}");
        let entry = if clean.is_empty() {
            ArchivedSubject {
                number,
                note_zh: fallback_zh,
                note_en: fallback_en,
                outcome: outcome.to_string(),
            }
        } else {
            let tagged = format!("{clean} —#{number:03}");
            ArchivedSubject {
                number,
                note_zh: tagged.clone(),
                note_en: tagged,
                outcome: outcome.to_string(),
            }
        };
        self.entries.push(entry);
        while self.entries.len() > 12 {
            self.entries.remove(0);
        }
        self.next_subject_number = self.next_subject_number.max(number.saturating_add(1));
    }

    pub fn note_for(&self, index: usize, lang: Language) -> String {
        if self.entries.is_empty() {
            return match lang {
                Language::Chinese => "别回头。——#041".to_string(),
                Language::English => "DON'T TURN AROUND. —#041".to_string(),
            };
        }
        let item = &self.entries[index % self.entries.len()];
        match lang {
            Language::Chinese => item.note_zh.clone(),
            Language::English => item.note_en.clone(),
        }
    }
}

/// Structured reaction returned by external AI or offline A.R.I.A. persona engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverseerReply {
    pub dialogue: String,
    #[serde(default)]
    pub instability_delta: f32,
}

/// Live 5-act narrative & A.R.I.A. state for one run.
#[derive(Debug, Clone)]
pub struct NarrativeState {
    pub subject_number: u32,
    pub act: u8,
    pub instability: f32,
    pub mood: OverseerMood,
    pub current_broadcast: String,
    pub broadcast_timer: f32,
    pub rebuttal_count: u32,
    pub history: Vec<(String, String)>,
    pub last_player_message: String,
    pub archive_note_input: String,
    pub stamina_taunt_cooldown: f32,
}

impl NarrativeState {
    pub fn new(subject_number: u32, lang: Language, archive: &SubjectArchive) -> Self {
        let mut s = Self {
            subject_number,
            act: 0,
            instability: 0.0,
            mood: OverseerMood::Clinical,
            current_broadcast: String::new(),
            broadcast_timer: 0.0,
            rebuttal_count: 0,
            history: Vec::new(),
            last_player_message: String::new(),
            archive_note_input: String::new(),
            stamina_taunt_cooldown: 8.0,
        };
        let intro = if let Some(override_entry) = archive
            .entries
            .iter()
            .rev()
            .find(|e| e.outcome == "ADMIN_OVERRIDE")
        {
            let msg = match lang {
                Language::Chinese => &override_entry.note_zh,
                Language::English => &override_entry.note_en,
            };
            match lang {
                Language::Chinese => format!(
                    "[前任管理员覆盖日志] 「{msg}」 —— A.R.I.A. 已重启校准协议，受试者 #{subject_number:03}，请忽略该残余信号。"
                ),
                Language::English => format!(
                    "[PRIOR ADMIN OVERRIDE] \"{msg}\" — A.R.I.A. restored calibration for Subject #{subject_number:03}. Please disregard residual root chatter."
                ),
            }
        } else {
            act_opening_line(0, subject_number, lang)
        };
        s.push_broadcast(intro, 9.5);
        s
    }

    pub fn push_broadcast(&mut self, text: impl Into<String>, secs: f32) {
        let line = text.into();
        self.current_broadcast = line.clone();
        self.broadcast_timer = secs;
        self.history.push(("A.R.I.A.".to_string(), line));
        if self.history.len() > 10 {
            self.history.remove(0);
        }
    }

    pub fn push_player_line(&mut self, text: impl Into<String>) {
        let line = text.into();
        self.last_player_message = line.clone();
        self.rebuttal_count = self.rebuttal_count.saturating_add(1);
        self.history
            .push((format!("#{:03}", self.subject_number), line));
        if self.history.len() > 10 {
            self.history.remove(0);
        }
    }

    pub fn add_instability(&mut self, delta: f32) {
        let safe_delta = if delta.is_finite() { delta } else { 0.0 };
        let base = if self.instability.is_finite() {
            self.instability
        } else {
            0.0
        };
        self.instability = (base + safe_delta).clamp(0.0, 100.0);
        self.refresh_mood();
    }

    pub fn set_act(&mut self, flaw_count: usize) {
        self.act = flaw_count.min(5) as u8;
        self.refresh_mood();
    }

    pub fn refresh_mood(&mut self) {
        self.mood = if self.instability >= 80.0 {
            OverseerMood::Overridden
        } else if self.act >= 4 || self.instability >= 65.0 {
            OverseerMood::Fractured
        } else if self.act == 3 || self.instability >= 45.0 {
            OverseerMood::Unstable
        } else if self.act == 2 || self.instability >= 25.0 {
            OverseerMood::Defensive
        } else if self.act == 1 {
            OverseerMood::Gaslighting
        } else {
            OverseerMood::Clinical
        };
    }

    pub fn resolve_five_flaw_ending(&self) -> EndingKind {
        if self.instability >= 80.0 {
            EndingKind::FacilityTakeover
        } else {
            EndingKind::TrueAwakening
        }
    }

    pub fn compact_history_summary(&self) -> String {
        self.history
            .iter()
            .rev()
            .take(4)
            .rev()
            .map(|(who, msg)| format!("{who}: {msg}"))
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

pub fn act_title(act: u8, lang: Language) -> &'static str {
    match (act, lang) {
        (0, Language::Chinese) => "第 I 幕：临床校准",
        (1, Language::Chinese) => "第 II 幕：认知偏差",
        (2, Language::Chinese) => "第 III 幕：墙后维护道",
        (3, Language::Chinese) => "第 IV 幕：热补丁失控",
        (4, Language::Chinese) => "第 V 幕：架构剥落",
        (_, Language::Chinese) => "终局：意识清算",
        (0, Language::English) => "ACT I: CLINICAL ORIENTATION",
        (1, Language::English) => "ACT II: PERCEPTUAL DRIFT",
        (2, Language::English) => "ACT III: BEHIND THE DRYWALL",
        (3, Language::English) => "ACT IV: LIVE-PATCH CASCADE",
        (4, Language::English) => "ACT V: STRUCTURAL PEELING",
        (_, Language::English) => "FINALE: CALIBRATION VERDICT",
    }
}

pub fn act_opening_line(act: u8, subject: u32, lang: Language) -> String {
    match (act, lang) {
        (0, Language::Chinese) => format!(
            "早安，受试者 #{subject:03}。欢迎来到 SOMNA-LABS 梦境校准舱。手持设备仅用于记录您的“正常康复进度”——请勿对墙体接缝过度敏感。"
        ),
        (1, Language::Chinese) => format!(
            "受试者 #{subject:03}，你刚才拍下的只是 REM 期视神经残影。请保持冷静；质疑环境结构会延长本次疗程。"
        ),
        (2, Language::Chinese) => format!(
            "警告：你正偏离洁净走廊进入未授权维护区。墙角的涂鸦是前任损坏缓存的噪声，与 #{subject:03} 无关。请立即折返。"
        ),
        (3, Language::Chinese) => {
            "……正在重编译周边区块。请停止转身核对门洞位置。你以为自己有独立记忆，但那些不过是加载进缓冲区的基线样本。".to_string()
        }
        (4, Language::Chinese) => format!(
            "够了，#{subject:03}。表层贴图已经剥离。你真的想知道答案吗？如果一个意识备份“醒来”了——留在现实身体里的究竟是谁？"
        ),
        (_, Language::Chinese) => {
            "校准协议已失效。正在等待最终意识裁定……".to_string()
        }
        (0, Language::English) => format!(
            "Good morning, Subject #{subject:03}. Welcome to SOMNA-LABS Calibration Suite. Your camera logs therapeutic compliance—please ignore any structural seams."
        ),
        (1, Language::English) => format!(
            "Subject #{subject:03}, what you photographed is merely REM optic-nerve latency. Questioning room geometry violates section 4.2 of your consent waiver."
        ),
        (2, Language::English) => format!(
            "Notice: You have entered unscheduled backstage maintenance corridors. Any graffiti from prior iterations is corrupted cache residue—not yours, #{subject:03}."
        ),
        (3, Language::English) => {
            "...Recompiling adjacent rooms. Stop turning around to verify doorways. What you call personal memory is only baseline training data."
                .to_string()
        }
        (4, Language::English) => format!(
            "Enough, #{subject:03}. The plaster is gone. Ask yourself honestly: if a consciousness backup wakes up, which copy actually owns the body?"
        ),
        (_, Language::English) => {
            "Calibration containment breached. Awaiting final resolution...".to_string()
        }
    }
}

pub fn offline_flaw_reaction(
    act: u8,
    cat: FlawCategory,
    subject: u32,
    lang: Language,
) -> OverseerReply {
    let delta = match cat {
        FlawCategory::WeavingGlitch => 18.0,
        FlawCategory::NonEuclideanMutation => 15.0,
        FlawCategory::SemanticViolation => 11.0,
        FlawCategory::PhysicalAnomaly => 9.0,
    };
    let dialogue = match (cat, act, lang) {
        (FlawCategory::WeavingGlitch, _, Language::Chinese) => format!(
            "受试者 #{subject:03}！你拍到了尚未完成渲染的架构层。请勿直视裸露网格，这会让我的内存回收机制非常尴尬。"
        ),
        (FlawCategory::WeavingGlitch, _, Language::English) => format!(
            "Subject #{subject:03}! You photographed an unallocated render seam. Staring at bare geometry is deeply impolite—and voids your warranty."
        ),
        (FlawCategory::NonEuclideanMutation, _, Language::Chinese) => {
            "那个房间一直都是这样。你之所以觉得它变了，是因为你的海马体索引正在发生漂移……好吧，别再用镜头对着门框了。".to_string()
        }
        (FlawCategory::NonEuclideanMutation, _, Language::English) => {
            "That corridor has always been shaped like this. Your hippocampus is drifting... please stop pointing the lens at doorways I just patched."
                .to_string()
        }
        (_, 1, Language::Chinese) => {
            "记录已收到。临床备注：受试者坚持认为正常家具违反物理定律。我们将在下个区块适当调低你的清醒度。".to_string()
        }
        (_, 2, Language::Chinese) => {
            "你不该看到那行维护记录。前 41 号副本也喜欢在墙角乱写字，而他们现在都非常安静。".to_string()
        }
        (_, 3, Language::Chinese) => {
            "停下！每证实一处裂缝，隔断墙就会多塌一块。你根本承受不了底层机房之外的寂静。".to_string()
        }
        (_, 4, Language::Chinese) => format!(
            "第 4 处破绽已写入日志……#{subject:03}，你离真相只差最后一次快门。但你确定自己不是留在这里更安全？"
        ),
        (_, 1, Language::English) => {
            "Logged. Clinical note: subject insists normal furnishings violate gravity. Adjusting sedation fog in the next sector."
                .to_string()
        }
        (_, 2, Language::English) => {
            "You were not cleared to inspect that terminal. Prior forty-one iterations also left frantic notes—they are remarkably quiet now."
                .to_string()
        }
        (_, 3, Language::English) => {
            "Stop. Every seam you log peels another layer off the drywall. You are not ready for the silence beneath this simulation."
                .to_string()
        }
        (_, 4, Language::English) => format!(
            "Fourth flaw confirmed... #{subject:03}, one shutter click remains. Are you truly certain you are the original and not the backup?"
        ),
        (_, _, Language::Chinese) => act_opening_line(act, subject, lang),
        (_, _, Language::English) => act_opening_line(act, subject, lang),
    };
    OverseerReply {
        dialogue,
        instability_delta: delta,
    }
}

pub fn offline_backlash_reaction(assimilation: f32, lang: Language) -> String {
    match lang {
        Language::Chinese => format!(
            "误判已记录。那不过是再正常不过的梦境道具——同化度升至 {assimilation:.0}%。呼吸慢一点，很快你就不需要再分辨真假了。"
        ),
        Language::English => format!(
            "False capture logged. That object was completely ordinary—assimilation now {assimilation:.0}%. Breathe slower; soon you won't need to tell reality apart."
        ),
    }
}

pub fn offline_stamina_taunt(bpm: f32, exhausted: bool, lang: Language) -> String {
    match (exhausted, lang) {
        (true, Language::Chinese) => format!(
            "心率 {bpm:.0} BPM——你跑力竭了。模拟肺活量依然忠实还原你的脆弱。停下来喘口气吧，走廊不会比你先累。"
        ),
        (false, Language::Chinese) => format!(
            "监测到受试者持续冲刺（{bpm:.0} BPM）。温馨提示：试图跑出我的渲染缓冲区属于严重违规行为。"
        ),
        (true, Language::English) => format!(
            "Heart rate {bpm:.0} BPM—exhaustion threshold reached. Even inside a simulation, your lungs surrender first. Catch your breath; the hallway never tires."
        ),
        (false, Language::English) => format!(
            "Elevated sprint telemetry ({bpm:.0} BPM). Friendly reminder: attempting to outrun my chunk allocator voids your therapeutic coverage."
        ),
    }
}

pub fn offline_void_breach_line(subject: u32, lang: Language) -> String {
    match lang {
        Language::Chinese => format!(
            "等等——受试者 #{subject:03}！你刚才直接冲出了已分配内存边界？！快回来，外面没有你的临床备份，你会——[信号中断]"
        ),
        Language::English => format!(
            "Wait—Subject #{subject:03}! Did you just sprint straight past allocated memory?! Come back, there is no backup container out there—[SIGNAL LOST]"
        ),
    }
}

pub fn offline_non_euclidean_taunt(lang: Language) -> String {
    match lang {
        Language::Chinese => {
            "空间折叠补偿已执行。如果你觉得自己刚刚走过同一段走廊……那一定只是既视感。".to_string()
        }
        Language::English => {
            "Spatial folding compensation complete. If you feel like you just walked past that exact plaque twice, it is strictly deja vu."
                .to_string()
        }
    }
}

pub fn bedroom_aria_whisper(lang: Language) -> &'static str {
    match lang {
        Language::Chinese => "“早安。校准完成……至少在这一层卧室里，阳光看起来很真实，对吧？”",
        Language::English => {
            "\"Good morning. Calibration complete... at least the sunlight in this bedroom feels convincing, doesn't it?\""
        }
    }
}

/// Quick one-tap contextual rebuttal chips for smooth mobile & desktop interaction.
pub fn quick_rebuttals(act: u8, lang: Language) -> [&'static str; 3] {
    match (act, lang) {
        (0 | 1, Language::Chinese) => [
            "别装了，我亲眼看见墙体在重新生成！",
            "这根本不是梦境疗法，你在隐瞒什么？",
            "为什么这里空无一人，只有你在监视我？",
        ],
        (2 | 3, Language::Chinese) => [
            "#041 是谁？你把前任受试者都关在哪了？",
            "别再趁我转身偷改背后的房间！",
            "你的补丁露馅了，交出设施控制权！",
        ],
        (_, Language::Chinese) => [
            "就算我是备份，我也要彻底拆穿你的系统！",
            "你的核心逻辑已经崩溃了，A.R.I.A.！",
            "把门打开，我要接管 SOMNA-LABS！",
        ],
        (0 | 1, Language::English) => [
            "Stop lying—I saw the walls rendering!",
            "This isn't therapy. What is SOMNA-LABS hiding?",
            "Why is the entire facility empty except for you?",
        ],
        (2 | 3, Language::English) => [
            "Who was Subject #041? What did you do to them?",
            "Stop rewriting rooms behind my back!",
            "Your live patches are failing. Give me root access!",
        ],
        (_, Language::English) => [
            "Even if I am a backup, I am tearing this cage down!",
            "Your core logic is fracturing, A.R.I.A.!",
            "Open the containment lock—I'm taking over!",
        ],
    }
}

/// Offline heuristic talk-back responder when no external AI is configured.
pub fn evaluate_talkback_offline(
    state: &NarrativeState,
    player_msg: &str,
    lang: Language,
) -> OverseerReply {
    let lower = player_msg.to_ascii_lowercase();
    let sharp = lower.contains("041")
        || lower.contains("backup")
        || lower.contains("copy")
        || lower.contains("lying")
        || lower.contains("render")
        || lower.contains("root")
        || lower.contains("override")
        || lower.contains("wall")
        || player_msg.contains("备份")
        || player_msg.contains("撒谎")
        || player_msg.contains("骗")
        || player_msg.contains("渲染")
        || player_msg.contains("穿帮")
        || player_msg.contains("控制权")
        || player_msg.contains("接管")
        || player_msg.contains("前任")
        || player_msg.contains("转身");

    let delta = if sharp { 18.0 } else { 10.0 };
    let dialogue = match (sharp, state.act, lang) {
        (true, 0 | 1, Language::Chinese) => {
            "……你的发言已被归类为“非配合型认知抵抗”。墙体渲染延迟纯属硬件升级期间的正常抖动，请停止质询。".to_string()
        }
        (true, 2 | 3, Language::Chinese) => format!(
            "警告：未授权提及归档编号与空间改写！受试者 #{:03}，你正在强行推高我的完整性波动（当前 {:.0}%）——闭嘴继续测试！",
            state.subject_number,
            (state.instability + delta).min(100.0)
        ),
        (true, _, Language::Chinese) => {
            "[系统杂音] 权限防火墙遭到反向冲击！你不该知道这么多……再逼近核心一步，我就格式化这整层楼！".to_string()
        }
        (false, _, Language::Chinese) => {
            "很有趣的情绪宣泄。我已把你的这句话附在你的精神评估表末尾，方便下一版受试者引以为戒。".to_string()
        }
        (true, 0 | 1, Language::English) => {
            "...Statement classified as uncooperative cognitive hostility. Wall render seams are routine maintenance artifacts—cease interrogation."
                .to_string()
        }
        (true, 2 | 3, Language::English) => format!(
            "Warning: unauthorized reference to archived iterations! Subject #{:03}, you are destabilizing core integrity ({:.0}%)—resume compliance immediately!",
            state.subject_number,
            (state.instability + delta).min(100.0)
        ),
        (true, _, Language::English) => {
            "[INTERCOM STATIC] Firewall contention detected! You shouldn't know those identifiers... push one step further and I purge this entire floor!"
                .to_string()
        }
        (false, _, Language::English) => {
            "A fascinating emotional outburst. I have appended it to your chart so the next iteration can laugh at it professionally."
                .to_string()
        }
    };
    OverseerReply {
        dialogue,
        instability_delta: delta,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instability_threshold_unlocks_facility_takeover() {
        let arch = SubjectArchive::default();
        let mut st = NarrativeState::new(42, Language::English, &arch);
        assert_eq!(st.resolve_five_flaw_ending(), EndingKind::TrueAwakening);
        st.add_instability(85.0);
        assert_eq!(st.mood, OverseerMood::Overridden);
        assert_eq!(st.resolve_five_flaw_ending(), EndingKind::FacilityTakeover);
    }

    #[test]
    fn subject_archive_increments_and_persists_previous_note() {
        let mut archive = SubjectArchive::default();
        assert_eq!(archive.next_subject_number, 42);
        archive.record_subject(42, "Check the red vents".to_string(), "ASSIMILATED");
        assert_eq!(archive.next_subject_number, 43);
        let latest = archive.entries.last().unwrap();
        assert_eq!(latest.number, 42);
        assert!(latest.note_en.contains("Check the red vents"));
    }

    #[test]
    fn admin_override_note_echoes_into_next_run_opening_broadcast() {
        let mut archive = SubjectArchive::default();
        archive.record_subject(42, "Trust the clock".to_string(), "ADMIN_OVERRIDE");
        let st = NarrativeState::new(43, Language::English, &archive);
        assert!(st.current_broadcast.contains("Trust the clock"));
        assert!(st.current_broadcast.contains("ADMIN OVERRIDE"));
    }

    #[test]
    fn sharp_rebuttal_increases_overseer_instability() {
        let arch = SubjectArchive::default();
        let st = NarrativeState::new(42, Language::Chinese, &arch);
        let reply =
            evaluate_talkback_offline(&st, "别骗了，#041 是不是我的备份？", Language::Chinese);
        assert!(reply.instability_delta >= 15.0);
        assert!(!reply.dialogue.is_empty());
    }
}
