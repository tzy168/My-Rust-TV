use crate::theme::{
    draw_close_icon, draw_glossary_icon, top_icon_button, tv_pasteable_input_field_with_response,
    ThemePalette,
};
use egui::{Color32, Frame, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlossaryCategory {
    #[default]
    All,
    MarketCycle,
    BarsAndSignals,
    BarCounting,
    Reversals,
    GapsAndTargets,
    TradeManagement,
    FangFangTu,
}

impl GlossaryCategory {
    pub const ALL: [GlossaryCategory; 8] = [
        Self::All,
        Self::MarketCycle,
        Self::BarsAndSignals,
        Self::BarCounting,
        Self::Reversals,
        Self::GapsAndTargets,
        Self::TradeManagement,
        Self::FangFangTu,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::MarketCycle => "市场周期",
            Self::BarsAndSignals => "K线信号",
            Self::BarCounting => "数K回调",
            Self::Reversals => "反转形态",
            Self::GapsAndTargets => "缺口测量",
            Self::TradeManagement => "仓位数学",
            Self::FangFangTu => "方方土口诀",
        }
    }
}

pub struct GlossaryTerm {
    pub id: &'static str,
    pub en: &'static str,
    pub abbr: &'static str,
    pub zh: &'static str,
    pub alias: &'static str,
    pub category: GlossaryCategory,
    pub summary: &'static str,
    pub detail: &'static str,
    pub chart_cues: &'static str,
    pub trading_tips: &'static str,
    pub related: &'static [&'static str],
}

pub const TERMS: &[GlossaryTerm] = &[
    // ── 一、市场周期与背景 (11) ───────────────────────────────────────────
    GlossaryTerm {
        id: "market_cycle",
        en: "Market Cycle",
        abbr: "MCY",
        zh: "市场周期",
        alias: "四大状态循环",
        category: GlossaryCategory::MarketCycle,
        summary: "市场在突破、紧密通道、宽通道与交易区间四种状态间不断循环。",
        detail: "阿尔·布鲁克斯认为任何市场、任何周期都处于四种阶段之一：强突破（BO）→ 紧密通道（TC）→ 宽通道（BC）→ 交易区间（TR），然后再酝酿下一次突破。识别当前处于哪一阶段，是决定用顺势追单、回调加仓还是高抛低吸的首要前提。",
        chart_cues: "BO 阶段 K 线大实体几乎无重叠且远离 EMA20；TC 阶段回调极小且紧贴同侧；BC 阶段出现双向腿和明显回踩 EMA20；TR 阶段 K 线横穿 EMA20 且上下影线密集。",
        trading_tips: "新手最常犯的错是在交易区间里追突破，或在强突破里逆势猜顶。每次开仓前先问一句：现在是趋势还是区间？",
        related: &["breakout", "tight_channel", "broad_channel", "trading_range", "context"],
    },
    GlossaryTerm {
        id: "breakout",
        en: "Breakout",
        abbr: "BO",
        zh: "突破",
        alias: "强趋势启动 / 尖峰 Spike",
        category: GlossaryCategory::MarketCycle,
        summary: "连续强趋势 K 线有效收在关键支撑/阻力或均线之外，确立新方向。",
        detail: "突破是指一方力量彻底压倒另一方，价格以大实体趋势 K 线果断穿过前高/前低、区间边界、趋势线或 EMA20，并且后续出现跟随 K 线（FT）。真正的突破往往形成尖峰（Spike），是市场周期中动能最强的阶段。",
        chart_cues: "实体饱满、收盘靠近极值、影线短小、突破后 K 线之间几乎没有重叠，且突破 K 线低点/高点与前一根形成微缺口。",
        trading_tips: "强突破初期宁可小仓位顺势市价追单（买收/卖收），也不要轻易逆势挂限价单接飞刀。若突破后紧跟一根大反向 K 线，警惕假突破。",
        related: &["follow_through_bar", "failed_breakout", "bo_pb", "strong_vs_weak_bo", "spike_and_channel"],
    },
    GlossaryTerm {
        id: "tight_channel",
        en: "Tight Channel",
        abbr: "TC",
        zh: "紧密通道",
        alias: "窄通道 / 强通道",
        category: GlossaryCategory::MarketCycle,
        summary: "回调极浅（通常仅 1~2 根 K 线）且持续沿趋势推进的通道。",
        detail: "紧密通道本质上是小周期上的强突破。虽然 K 线开始出现少量重叠和影线，但反向力量依然很弱，回调幅度通常不超过前波段的 1/3，且很难持续跌破/突破 EMA20。在紧密通道中逆势做单的胜率极低。",
        chart_cues: "趋势线斜率较陡，价格大部分时间保持在 EMA20 同一侧，偶尔触及 EMA20 立即被弹回，回调常形成微型双底或单一 H1/L1。",
        trading_tips: "方方土常强调“窄通道只做顺势，不逆势抄顶摸底”。优先等待 H1/L1、20GB 或回踩 EMA20 顺势上车。",
        related: &["market_cycle", "broad_channel", "micro_channel", "always_in", "h1_l1"],
    },
    GlossaryTerm {
        id: "broad_channel",
        en: "Broad Channel",
        abbr: "BC",
        zh: "宽通道",
        alias: "宽幅趋势通道",
        category: GlossaryCategory::MarketCycle,
        summary: "趋势方向仍存在，但回调较深、双向交易频繁的宽幅通道。",
        detail: "宽通道中顺势方仍略占优势，但逆势方也能通过阶段性回调获利，因此价格经常跌破小级别趋势线并深幅回踩甚至暂时穿过 EMA20。宽通道实际上非常像一个倾斜的交易区间。",
        chart_cues: "高低点持续抬高（或降低），但回调腿通常持续 5~15 根 K 线并有清晰的两段式回调（H2/L2），通道上下轨间距宽阔。",
        trading_tips: "宽通道适合在顺势回调至下轨/EMA20 时做波段多单，或在极端超买接近上轨且有强反转信号时短线剥头皮，并及时落袋。",
        related: &["tight_channel", "trading_range", "h2_l2", "blshs"],
    },
    GlossaryTerm {
        id: "trading_range",
        en: "Trading Range",
        abbr: "TR",
        zh: "交易区间",
        alias: "震荡区间 / 箱体",
        category: GlossaryCategory::MarketCycle,
        summary: "多空力量相对均衡，价格在上下边界之间反复拉锯。",
        detail: "交易区间通常在趋势耗尽后出现。在区间里，磁铁效应和真空测试占据主导，价格往往加速冲向区间边界却在边界处反转。Al Brooks 指出约 80% 的区间突破尝试最终会失败并回到区间内部。",
        chart_cues: "EMA20 走平并被 K 线反复上下穿越；大阴大阳交替出现，长影线、十字星、重叠 K 线比例高，缺乏持续跟随。",
        trading_tips: "区间内牢记 BLSHS（低买高卖做剥头皮），避免在区间中部盲目开仓；尽量在上下 1/3 边界等待假突破反转信号。",
        related: &["tight_trading_range", "blshs", "rule_of_80", "vacuum_test", "failed_breakout"],
    },
    GlossaryTerm {
        id: "tight_trading_range",
        en: "Tight Trading Range",
        abbr: "TTR",
        zh: "紧密交易区间",
        alias: "窄幅震荡 / 垃圾时间",
        category: GlossaryCategory::MarketCycle,
        summary: "高度压缩的横盘小箱体，K 线大量重叠且振幅极小。",
        detail: "TTR 通常持续 5~20 根或更多 K 线，振幅仅相当于 1~2 根正常趋势 K 线。此时买卖双方完全陷入僵持，任何顺势突破单或逆势反转单在内部都极易被双向止损。",
        chart_cues: "连续多根小实体 K 线和十字星并排挤压，EMA20 几乎成水平直线贯穿其中，高低点几乎齐平。",
        trading_tips: "新手最好的策略是空仓等待！TTR 是突破模式（BOM），等出现带强跟随的大实体突破 K 线后再顺势跟进。",
        related: &["trading_range", "barbwire", "bom", "doji"],
    },
    GlossaryTerm {
        id: "barbwire",
        en: "Barbwire",
        abbr: "BW",
        zh: "铁丝网",
        alias: "铁丝网形态",
        category: GlossaryCategory::MarketCycle,
        summary: "由 3 根以上重叠 K 线及至少 1 根十字星组成的极度纠结区间。",
        detail: "铁丝网是紧密交易区间中最具杀伤力的变种，长上下影线和十字星彼此缠绕，象征机构在关键位激烈换手或市场等待重大消息。在此区域使用突破单（Stop Order）极易反复扫损。",
        chart_cues: "3 根以上实体微小、影线长且彼此高度重叠的 K 线，中间夹杂明显十字星（Doji），EMA20 横穿中央。",
        trading_tips: "看见铁丝网先管住手！切忌在铁丝网内部用市价或突破单交易，应等待强趋势 K 线彻底收出铁丝网上下沿外且有跟随后再考虑。",
        related: &["tight_trading_range", "doji", "inside_bar", "bom"],
    },
    GlossaryTerm {
        id: "always_in",
        en: "Always In Long / Short",
        abbr: "AIL/AIS",
        zh: "永远在场方向",
        alias: "AIL / AIS 主导方向",
        category: GlossaryCategory::MarketCycle,
        summary: "如果此刻必须持有一笔仓位，你应该持有多单（AIL）还是空单（AIS）。",
        detail: "Al Brooks 用来量化当前市场绝对主导方向的思维工具。判断标准很简单：看最近谁刚刚打出强突破、连续趋势 K 线和良好跟随。市场永远非多即空，在方向模糊的 TTR 中可视为双向不明或暂不站队。",
        chart_cues: "AIL：连续阳线收高、回调不破前突破点、价格稳居 EMA20 上方。AIS：连续阴线收低、反弹受压 EMA20 下方。",
        trading_tips: "大多数新手亏损是因为在 AIS 时不断找理由抄底。做单前先自问“现在是 AIL 还是 AIS”，只顺着 Always In 方向做顺势单。",
        related: &["market_cycle", "breakout", "buy_sell_close", "context"],
    },
    GlossaryTerm {
        id: "context",
        en: "Context",
        abbr: "CTX",
        zh: "市场背景",
        alias: "左侧结构 / 大环境",
        category: GlossaryCategory::MarketCycle,
        summary: "决定某根信号 K 线是否值得交易的全部左侧历史结构。",
        detail: "价格行为学的核心口诀是“背景永远大于单根 K 线”。同一根漂亮的看涨锤子线，出现在强下跌通道中部是陷阱（坏信号），出现在交易区间下沿且形成双底则是高质量机会（好信号）。",
        chart_cues: "检查信号左侧 50~150 根 K 线：是否处于支撑阻力、EMA20 位置、是否经过两段回调（H2/L2）、是否刚发生强反转或高潮耗尽。",
        trading_tips: "不要看到单根反转 K 线就兴奋下单！先看左边发生了什么，再用信号 K 线决定具体入场价与止损。",
        related: &["signal_bar", "market_cycle", "two_reasons", "h2_l2"],
    },
    GlossaryTerm {
        id: "spike_and_channel",
        en: "Spike and Channel",
        abbr: "S&C",
        zh: "尖峰与通道",
        alias: "急涨/急跌后转通道",
        category: GlossaryCategory::MarketCycle,
        summary: "先出现快速强突破（尖峰），随后动能放缓进入同向通道。",
        detail: "这是日内最常见的趋势结构之一。尖峰代表急切追价的动能盘，随后获利盘开始回吐，价格演变为斜率较缓的通道。通道结束后，市场通常会回测通道起点，演变为交易区间。",
        chart_cues: "第一段为连续大实体同色 K 线（Spike），几乎无回调；紧接着斜率变缓、出现小回调和重叠 K 线但仍创新高/新低（Channel）。",
        trading_tips: "在 Spike 结束后的首次回调（Channel 起点）顺势上车性价比高；当通道出现三推楔形（Wedge）时，预期价格大概率回测通道起点。",
        related: &["breakout", "tight_channel", "wedge", "measured_move"],
    },
    GlossaryTerm {
        id: "trend_from_open",
        en: "Trend from the Open",
        abbr: "TFO",
        zh: "开盘即趋势",
        alias: "开盘趋势日",
        category: GlossaryCategory::MarketCycle,
        summary: "开盘后几乎没有像样回调，全天沿单一方向持续推进。",
        detail: "常见于重大消息、隔夜缺口或重要会议后（在加密市场也常见于美盘开盘 Killzone）。前几根 K 线就迅速确立 Always In 方向，全天大部分时间形成小回调趋势或尖峰与通道结构。",
        chart_cues: "开盘区间就是全天最高点或最低点，连续趋势 K 线迅速拉开与 EMA20 的距离，回调往往只跌 1~2 根。",
        trading_tips: "一旦确认开盘即趋势，尽早放弃逆势摸顶想法，利用 H1/L1 或 20GB 回调顺势上车并适当留仓做波段。",
        related: &["always_in", "breakout", "gap_bar_20", "spike_and_channel"],
    },

    // ── 二、K 线形态与信号 (14) ───────────────────────────────────────────
    GlossaryTerm {
        id: "trend_bar",
        en: "Trend Bar",
        abbr: "TB",
        zh: "趋势 K 线",
        alias: "大阳线 / 大阴线 / 强实体K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "实体占比大、上下影线短、收盘靠近极值的方向性 K 线。",
        detail: "趋势 K 线代表这一周期内多空某一方取得了绝对胜利。Al Brooks 把所有 K 线粗分为两类：趋势 K 线（Trend Bar）和交易区间 K 线（Doji/十字星）。连续多根趋势 K 线即是突破。",
        chart_cues: "实体占整根 K 线长度的 50%~60% 以上，看涨趋势 K 线收在顶部 1/3，看跌趋势 K 线收在底部 1/3。",
        trading_tips: "判断强弱看三点：实体大小、影线长度、相对前 10~20 根平均振幅（ATR）的大小。",
        related: &["doji", "shaved_bar", "surprise_bar", "breakout"],
    },
    GlossaryTerm {
        id: "doji",
        en: "Doji",
        abbr: "DJ",
        zh: "十字星 / 交易区间 K 线",
        alias: "平衡 K / 小实体K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "实体很小或几乎没有、收盘靠近中部的平衡 K 线。",
        detail: "广义上在 PA 中，凡是实体相对总长度很小、上下影线明显的 K 线都可归为 Doji（单根 K 线内部的微型交易区间）。它表明本周期内多空势均力敌，没有明确一方控盘。",
        chart_cues: "开盘价与收盘价接近，常见明显上影线和下影线；多根 Doji 连续出现往往构成紧密交易区间或铁丝网。",
        trading_tips: "单独的 Doji 通常是较差的反转信号 K 线；但如果它出现在强趋势中仅作为 1 根停顿，往往是中继信号（如 H1/L1）。",
        related: &["trend_bar", "barbwire", "tight_trading_range", "signal_bar"],
    },
    GlossaryTerm {
        id: "signal_bar",
        en: "Signal Bar",
        abbr: "SB",
        zh: "信号 K 线",
        alias: "信号 K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "触发你准备入场交易的那根关键 K 线。",
        detail: "信号 K 线是用来挂单入场（如做多时在其高点上方 1 Tick 挂买入突破单）的依据 K 线。好的看涨信号 K 线通常是收在高位、下影线长、实体适中的阳线；但好信号必须结合好背景才高胜率。",
        chart_cues: "看涨信号 K：阳线收盘接近最高价、上影线短、最好具备下影线体现承接力；看跌信号 K 反之。",
        trading_tips: "新手切记区分“好信号 K”与“坏信号 K”：若做多信号 K 却是大阴线或长上影线，即使背景不错也应等二次确认（H2）或降低风险。",
        related: &["entry_bar", "follow_through_bar", "context", "reversal_bar"],
    },
    GlossaryTerm {
        id: "entry_bar",
        en: "Entry Bar",
        abbr: "EB",
        zh: "入场 K 线",
        alias: "触发 K 线",
        category: GlossaryCategory::BarsAndSignals,
        summary: "实际触发并成交你入场挂单的那一根 K 线。",
        detail: "当你依据信号 K 线高点上方挂买入突破单（Stop Order）时，下一根价格突破该价位成交的 K 线就是入场 K 线。入场 K 线的收盘表现直接检验你的交易前提是否立刻得到市场认同。",
        chart_cues: "紧跟在信号 K 线右侧，向上突破信号 K 高点（做多）或向下跌破低点（做空）。",
        trading_tips: "如果入场 K 线收成一根强顺势实体 K 线，可安心持有；如果入场 K 线收成大反向长影线，说明可能遭遇陷阱，需提高警惕。",
        related: &["signal_bar", "follow_through_bar", "premise"],
    },
    GlossaryTerm {
        id: "follow_through_bar",
        en: "Follow-Through Bar",
        abbr: "FT",
        zh: "跟随 K 线",
        alias: "确认 K 线 / 延续 K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "紧跟突破或入场 K 线之后，继续朝同一方向推进的确认 K 线。",
        detail: "突破本身只说明有人试探，跟随 K 线（FT）才证明机构资金愿意在更高/更低价位持续接力。没有跟随的突破大概率演变为假突破或深幅回调。",
        chart_cues: "紧邻突破 K 线或入场 K 线的下一根（或两根）K 线，收盘同样靠近突破方向极值、实体同色且不大量吞没前一根。",
        trading_tips: "方方土非常强调“看跟随”：哪怕突破 K 线再大，只要紧跟一根大反向实体，立刻降低预期或考虑止损/反手。",
        related: &["breakout", "entry_bar", "strong_vs_weak_bo", "failed_breakout"],
    },
    GlossaryTerm {
        id: "inside_bar",
        en: "Inside Bar",
        abbr: "IB",
        zh: "内包 K 线",
        alias: "孕线 / 内含 K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "高点不高于前一根、低点不低于前一根的收敛 K 线。",
        detail: "内包 K 线代表波动率短期收缩，本质是小周期上的三角形整理。在强趋势中，内包 K 线常常是中继暂停（准备继续突破）；在支撑阻力位或大趋势末端，它也可以成为反转的信号 K 线。",
        chart_cues: "整根 K 线（含上下影线）完全被左侧母 K 线的高低点区间包住。",
        trading_tips: "强趋势中的单根内包 K 线往往顺势突破成功率高；但若连续出现多根内包或处于区间中部，则容易双向假突破。",
        related: &["outside_bar", "ii_iii_ioi", "bom", "signal_bar"],
    },
    GlossaryTerm {
        id: "outside_bar",
        en: "Outside Bar",
        abbr: "OB",
        zh: "外包 K 线",
        alias: "吞没 K / 外扩 K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "高点高于前一根且低点低于前一根的扩张 K 线。",
        detail: "外包 K 线代表本周期内多空都曾大幅发力、波动突然放大。它本质上是 1 根 K 线构成的小交易区间，方向判断取决于它收在极值附近还是中部，以及当前所处背景。",
        chart_cues: "最高价大于前高且最低价小于前低，整根 K 线完全吞噬左侧 K 线范围。",
        trading_tips: "由于振幅极大，直接以外包 K 线极值做止损风险很高；很多老手会等待外包 K 线之后出现内包确认（ioi）或回踩一半再入场。",
        related: &["inside_bar", "ii_iii_ioi", "outside_up_down", "reversal_bar"],
    },
    GlossaryTerm {
        id: "ii_iii_ioi",
        en: "ii / iii / ioi Pattern",
        abbr: "ii/ioi",
        zh: "连续内包 / 内外内组合",
        alias: "双孕线 / 三孕线",
        category: GlossaryCategory::BarsAndSignals,
        summary: "高度收敛的 2~3 根 K 线组合，常作为突破模式（BOM）前兆。",
        detail: "ii 是连续两根内包 K 线（iii 是三根），ioi 是内包-外包-内包组合。它们在小周期上通常对应完美的对称三角形或极紧旗形，往往预示即将出现一段快速移动。",
        chart_cues: "ii：连续 2 根高点不抬高、低点不创新低的小 K 线；ioi：中间一根包住前后两根或右侧再次收窄。",
        trading_tips: "在强趋势末期出现 ii 可能是最后旗形（Final Flag）；在趋势启动或支撑位出现，则适合在其上下沿挂突破单跟随优势方向。",
        related: &["inside_bar", "outside_bar", "bom", "final_flag"],
    },
    GlossaryTerm {
        id: "climax_bar",
        en: "Climax Bar",
        abbr: "CLX",
        zh: "高潮 K 线",
        alias: "情绪宣泄 K / 抢购高潮 BC / 恐慌抛售 SC",
        category: GlossaryCategory::BarsAndSignals,
        summary: "趋势运行一段后突然出现的异常巨大同向 K 线，往往意味着动能短期透支。",
        detail: "高潮分为买入高潮（Buy Climax）和卖出高潮（Sell Climax）。当趋势已经持续较长时间（如 20 根以上）并远离均线，突然出现一根远超平时振幅 2~3 倍的巨量趋势 K 线，往往是最后一批追涨杀跌盘和空头回补盘集中涌出。",
        chart_cues: "相对前 10~20 根 K 线体积明显暴增、远离 EMA20，有时伴随长影线或后续立即失去跟随。",
        trading_tips: "见到高潮 K 线不要盲目市价追高/杀跌，也不要第一根就急着重仓摸顶；高潮后更常见的走势是进入交易区间（TBTL）或回测 EMA20。",
        related: &["exhaustion_bar", "exhaustion_gap", "tbtl", "parabolic_wedge"],
    },
    GlossaryTerm {
        id: "exhaustion_bar",
        en: "Exhaustion Bar",
        abbr: "EXH",
        zh: "耗尽 K 线",
        alias: "衰竭 K / 竭尽 K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "趋势末端冲刺后缺乏跟随、迅速回吐的衰竭信号 K 线。",
        detail: "突破初期出现的大趋势 K 线叫“测量/突破缺口启动”，而在趋势持续很久、连续多腿推进后出现的超大 K 线，则很可能是“耗尽”。区别二者最直接的办法就是看随后 1~3 根 K 线能否持续收在其外。",
        chart_cues: "位于三推楔形末端或远离 EMA20 的极端位置，出现后迅速被反向实体吞没或引发连续反向 K 线。",
        trading_tips: "当手里已有顺势波段单时，出现耗尽 K 线是极佳的分批止盈位置；若想反转开仓，仍需等待次高点/次低点或强反转确认。",
        related: &["climax_bar", "exhaustion_gap", "follow_through_bar", "wedge"],
    },
    GlossaryTerm {
        id: "shaved_bar",
        en: "Shaved Bar",
        abbr: "SHV",
        zh: "光头/光脚趋势 K 线",
        alias: "无影线强趋势K",
        category: GlossaryCategory::BarsAndSignals,
        summary: "开盘即极值或收盘即极值（几乎无影线）的极强趋势 K 线。",
        detail: "例如光头阳线（Shaved Top）代表多头一直买到最后一秒都未松手；光脚阴线（Shaved Bottom）代表空头全程压制。这通常意味着强动能大概率还有后续惯性。",
        chart_cues: "阳线几乎没有上影线（open/close 紧贴 high/low），阴线几乎没有下影线。",
        trading_tips: "在突破初期出现光头光脚 K 线，说明机构急于成交，顺势跟随或回调小止损介入胜率较高；若出现在趋势末期则谨防买盘耗尽。",
        related: &["trend_bar", "breakout", "buy_sell_close"],
    },
    GlossaryTerm {
        id: "surprise_bar",
        en: "Surprise Bar",
        abbr: "SUR",
        zh: "意外 K 线",
        alias: "突袭 K 线 / 大反转柱",
        category: GlossaryCategory::BarsAndSignals,
        summary: "出乎市场绝大多数交易者意料的超大方向性 K 线。",
        detail: "通常出现在消息公布瞬间或机构集中扫单时，实体远超近期平均振幅并瞬间打破此前结构。由于大量交易者措手不及被迫平仓止损，意外 K 线往往至少会带来第二段同向推动（Measured Move）。",
        chart_cues: "单根实体通常是近期 K 线的 2~4 倍，直接吞没前 3~10 根 K 线区间并强行穿越 EMA20。",
        trading_tips: "遇到意外 K 线，先不要急着逆势抄底/摸顶；顺着意外 K 线方向等待第一次小回调或跟随确认，通常更容易获利。",
        related: &["breakout", "measured_move", "always_in"],
    },
    GlossaryTerm {
        id: "reversal_bar",
        en: "Reversal Bar",
        abbr: "RB",
        zh: "反转 K 线",
        alias: "锤子线 / 流星线 / Pin Bar",
        category: GlossaryCategory::BarsAndSignals,
        summary: "盘中先创极值试探失败，随后大幅拉回并收在反向极值附近的 K 线。",
        detail: "看涨反转 K 线先跌破支撑扫损，然后买盘强势拉起收在顶部 1/3（常带长下影线和阳实体）；看跌反转 K 线则相反。但它单独出现并非必涨/必跌信号，仍需结合左侧背景判断是否处于关键位置。",
        chart_cues: "影线占总长度 1/3~1/2 以上，收盘价回到另一端，最好与前低/前高形成微双底或刺穿通道线。",
        trading_tips: "强趋势里第一根反转 K 线大概率只是小回调（或被当成顺势加仓点），真正高胜率的反转 K 线多出现在双底/双顶、楔形三推或区间边界。",
        related: &["signal_bar", "context", "dt_db", "mtr"],
    },
    GlossaryTerm {
        id: "outside_up_down",
        en: "Outside Up / Outside Down",
        abbr: "OO/OU/OD",
        zh: "外包收阳/收阴（连续外扩）",
        alias: "连续外包 / 扩张吞没",
        category: GlossaryCategory::BarsAndSignals,
        summary: "外包 K 线强势收在高位（OU）或低位（OD），OO 指连续两根外包。",
        detail: "外包收阳（Outside Up）且收在顶部说明买盘在扫掉下方止损后彻底掌控局面；外包收阴（Outside Down）则相反。若出现 OO（外包套外包），代表双方激烈博弈波动失控，常见于扩散三角形。",
        chart_cues: "OU：下破前低后反抽并上破前高，最终收在高位；OD：上破前高后砸盘下破前低收在低位。",
        trading_tips: "在交易区间下沿出现的 OU 或上沿出现的 OD 往往具有较好的反转意义，但需确认左侧止损空间合理。",
        related: &["outside_bar", "triangle", "reversal_bar"],
    },

    // ── 三、数 K 线与回调 (11) ────────────────────────────────────────────
    GlossaryTerm {
        id: "pullback",
        en: "Pullback",
        abbr: "PB",
        zh: "回调 / 回撤",
        alias: "趋势中的休整",
        category: GlossaryCategory::BarCounting,
        summary: "趋势运行期间短暂反向移动，本质是逆势方尝试反转但尚未成功。",
        detail: "只要价格还没有跌破前一个重要波段起点并形成新结构，上升中的下跌都叫回调（Pullback）。Al Brooks 指出回调通常持续 1~20 根 K 线，最常见的优质回调是回踩 EMA20 或前突破点并走出两段式结构（H2/L2）。",
        chart_cues: "上升趋势中出现低于前一根低点的 K 线即开始回调；下降趋势中出现高于前一根高点的 K 线即开始反弹。",
        trading_tips: "记住一个重要规律：所有回调本质上都是小周期上的交易区间，回调越浅说明主趋势越强；回调超过 20 根则接近“无尽回调”，需警惕反转。",
        related: &["h1_l1", "h2_l2", "endless_pullback", "bo_pb"],
    },
    GlossaryTerm {
        id: "h1_l1",
        en: "High 1 / Low 1",
        abbr: "H1/L1",
        zh: "高 1 / 低 1（第一次尝试恢复趋势）",
        alias: "第一买点 / 第一卖点",
        category: GlossaryCategory::BarCounting,
        summary: "回调开始后，第一根高点突破前一根高点（H1）或低点跌破前一根低点（L1）的 K 线。",
        detail: "数 K 线是 Al Brooks 用来跟踪顺势入场节奏的核心工具。上升回调中，第一根向上突破前 K 线高点的 K 线叫 H1，代表多头首次尝试恢复涨势。在强突破和紧密通道里，H1/L1 往往就足够延续趋势。",
        chart_cues: "本工具 PA 指标会直接标注 H1 / L1。上升回调中若价格在 EMA20 上方出现收高的阳线突破前 K 高点，即为标准 H1。",
        trading_tips: "强趋势（窄通道）优先做 H1/L1；在宽通道或震荡偏强行情中，H1 经常失败并再走一段形成 H2，此时等待二次确认更稳妥。",
        related: &["h2_l2", "h3_l3", "pullback", "tight_channel"],
    },
    GlossaryTerm {
        id: "h2_l2",
        en: "High 2 / Low 2",
        abbr: "H2/L2",
        zh: "高 2 / 低 2（二次顺势入场信号）",
        alias: "二段式回调 / ABC 顺势买点",
        category: GlossaryCategory::BarCounting,
        summary: "H1 失败后再回调一次，第二次尝试恢复原趋势的经典高胜率信号。",
        detail: "H2 是上涨趋势中最经典的做多形态（L2 是下跌趋势中最经典的做空形态）。它对应两段式回调（AB=CD），洗掉了第一次急于抄底的浮筹并回测均线或支撑后，再次启动的胜率与盈亏比通常显著优于 H1。",
        chart_cues: "上涨中出现 H1 → 再创回调新低 → 再次出现高点突破前 K 高点即为 H2；形态上常表现为双底牛旗或回踩 EMA20 企稳。",
        trading_tips: "本工具 PA 指标会重点高亮 H2 / L2。方方土和 Al Brooks 都建议新手把 **EMA20 附近的高质量 H2/L2** 作为第一套重点练习的顺势系统。",
        related: &["h1_l1", "h3_l3", "two_legged_pb", "ema20", "context"],
    },
    GlossaryTerm {
        id: "h3_l3",
        en: "High 3 / Low 3",
        abbr: "H3/L3",
        zh: "高 3 / 低 3（楔形旗形计数）",
        alias: "三推回调 / 楔形旗形买点",
        category: GlossaryCategory::BarCounting,
        summary: "回调中第三次尝试恢复主趋势，往往形成楔形牛旗或熊旗。",
        detail: "当 H1 和 H2 都失败、价格又向下走出第三段小腿后再次突破前高，即构成 H3（空头为 L3）。由于三段逆势推动耗尽了回调动能，在健康趋势中 H3/L3 本质上就是顺势的楔形回调形态（Wedge Flag）。",
        chart_cues: "回调期间出现三个逐渐走低的波谷（上涨趋势中）并连成倾斜下轨，第三推后收出强阳反转 K 线。",
        trading_tips: "注意区分“宽通道中的 H3 顺势旗形”与“交易区间/弱趋势里的多次失败”。若 H3 仍跌破整个主波段起点，说明市场已转入空头或大区间。",
        related: &["h2_l2", "wedge", "pullback", "dt_db"],
    },
    GlossaryTerm {
        id: "bo_pb",
        en: "Breakout Pullback",
        abbr: "BO PB",
        zh: "突破回调",
        alias: "突破后回踩",
        category: GlossaryCategory::BarCounting,
        summary: "强突破发生后 1~5 根 K 线内出现的小幅回踩，是顺势确认上车点。",
        detail: "突破后，部分早期获利盘平仓、先前被套的逆势盘急于保本离场，会导致价格短暂回踩刚突破的水平位或趋势线。只要回调浅且未重新跌回原区间内部，就构成了高确定性的二次顺势入场机会。",
        chart_cues: "本工具 PA 指标会自动标注 BO → BP。理想回踩幅度小于突破腿的 50%，K 线实体小且很快再次收出同向趋势 K 线。",
        trading_tips: "若突破瞬间没敢追单，BO PB 是最适合新手的“补票”位置，止损可以放在突破起点或回踩低点下方，盈亏比清晰。",
        related: &["breakout", "bo_test", "h1_l1", "measured_move"],
    },
    GlossaryTerm {
        id: "bo_test",
        en: "Breakout Test",
        abbr: "BO Test",
        zh: "突破测试",
        alias: "回测突破位 / 顶底转换测试",
        category: GlossaryCategory::BarCounting,
        summary: "价格在一段推进后返回并精确测试之前突破点的行为。",
        detail: "与立即出现的 BO PB 不同，突破测试可能发生在突破后的 10~40 根 K 线。当初在突破点被套并死扛的逆势方，以及错失突破的顺势机构，都会在价格回到突破位时大量挂单成交，形成强支撑/阻力转换。",
        chart_cues: "价格从上方回落触及前高水平线（或略微刺破几个 Tick），形成长下影线或微双底后重新拉起。",
        trading_tips: "观察测试处是否守住：守住则延续趋势；若强力跌回突破位并收在原区间内，则是突破彻底失败，预期价格回探区间另一端。",
        related: &["bo_pb", "failed_breakout", "magnet", "breakeven_stop"],
    },
    GlossaryTerm {
        id: "micro_channel",
        en: "Micro Channel",
        abbr: "MC",
        zh: "微型通道",
        alias: "微通道（极强单边动能）",
        category: GlossaryCategory::BarCounting,
        summary: "连续多根 K 线的低点不破前低（多头）或高点不破前高（空头）。",
        detail: "微型通道是最极致的紧通道：每根 K 线都在保护前一根的极值，说明市场根本不给等待回调的人上车机会，逆势方连制造 1 Tick 回调的能力都没有。一般持续 5~10 根以上即可确认极强动能。",
        chart_cues: "上涨微通道：连续多根 K 线 low >= 前一根 low；下跌微通道：high <= 前一根 high，中间几乎无反转。",
        trading_tips: "面对微通道切忌逆势开仓！即使第一次跌破微通道低点，80% 概率也只是第一次小回调（会被买回），往往至少还会再测一次高点。",
        related: &["tight_channel", "breakout", "rule_of_80", "always_in"],
    },
    GlossaryTerm {
        id: "endless_pullback",
        en: "Endless Pullback",
        abbr: "EPB",
        zh: "无尽回调",
        alias: "深幅/冗长回调（疑似反转）",
        category: GlossaryCategory::BarCounting,
        summary: "回调持续超过 20 根 K 线或出现强逆势突破，趋势性质发生质变。",
        detail: "健康的顺势回调通常节奏紧凑且很快恢复趋势。当回调一直绵延超过 20 根 K 线、不断下移并反复压制在 EMA20 下方时，它已经不再是“简单回调”，而演变成交易区间甚至新反向趋势。",
        chart_cues: "连续超过 20 根 K 线无法突破原高点，期间 H1/H2/H3 接连失败，反弹高点不断降低，EMA20 由支撑转为压力。",
        trading_tips: "新手最容易死扛“我以为这只是回调”。一旦超过 20 根或出现强反向破位，放弃执念，重新以区间或反转视角评估 Always In。",
        related: &["pullback", "h2_l2", "trading_range", "mtr"],
    },
    GlossaryTerm {
        id: "two_legged_pb",
        en: "Two-Legged Pullback",
        abbr: "2LPB",
        zh: "两段式回调",
        alias: "AB=CD 回调 / 两次下探",
        category: GlossaryCategory::BarCounting,
        summary: "由两段同向调整腿（中间夹一次小反弹）组成的标准修正结构。",
        detail: "市场几乎从不走直线，两段式回调（Leg 1 → 反弹 → Leg 2）是价格行为学中最普遍的修正节奏。它既给了交易者充足的心理确认时间，也常常完成小级别等距测量（Leg 1 ≈ Leg 2）。",
        chart_cues: "上升趋势回调呈现明显的两波下跌与中间一次小反抽，对应数 K 线里的 H2 结构，第二段低点常触及 EMA20。",
        trading_tips: "Al Brooks 有名言：市场喜欢做两段（Market loves to do two legs）。看到第一段回调时不要急，耐心等第二段走完再结合信号 K 入场。",
        related: &["h2_l2", "measured_move", "tbtl", "pullback"],
    },
    GlossaryTerm {
        id: "gap_bar_20",
        en: "20 Gap Bar",
        abbr: "20GB",
        zh: "20 根均线缺口 K 线",
        alias: "20 均线缺口买/卖点",
        category: GlossaryCategory::BarCounting,
        summary: "价格连续 20 根以上未触及 EMA20 后，首次回踩均线产生的顺势信号。",
        detail: "连续 20 根以上 K 线完全悬浮在 EMA20 同侧（低点>EMA20 或高点<EMA20），证明趋势极其强劲。当价格终于第一次回踩甚至轻微刺破 EMA20 时，此前踏空的机构资金会争相在此上车，形成高胜率顺势买/卖点。",
        chart_cues: "本工具 PA 指标已内置 20GB 检测。数出至少 20 根 K 线整根脱离 EMA20，随后首次触碰 EMA20 并出现顺势企稳或反转 K 线。",
        trading_tips: "20GB 的第一次回踩通常至少会去重新测试前高/前低（Test of Extreme）；但若趋势已历时极久且刚出现巨幅高潮，则需防范 MTR。",
        related: &["ema20", "tight_channel", "bo_test", "pullback"],
    },
    GlossaryTerm {
        id: "ema20",
        en: "20-Bar Exponential Moving Average",
        abbr: "EMA20",
        zh: "20 周期指数移动平均线",
        alias: "20EMA（Al Brooks 唯一均线）",
        category: GlossaryCategory::BarCounting,
        summary: "Al Brooks 价格行为学唯一依赖的动态参考均线，用于衡量趋势与回归。",
        detail: "Al Brooks 的图表极度简洁，只放一根 EMA20。它既不是死板的买卖金叉死叉指标，也不是必守支撑线，而是用来直观判断：① 价格离均值有多远；② 趋势强弱（连续脱离多少根）；③ 市场是否处于横盘震荡（均线走平并被反复穿越）。",
        chart_cues: "强趋势：价格长时间运行在 EMA20 单侧，回踩即获支撑/压制；交易区间：EMA20 水平走平，K 线频繁上下穿梭。",
        trading_tips: "回放练习时建议先只开裸 K + EMA20，锻炼用肉眼识别斜率、缺口 K 线（Gap Bar）以及均线磁铁吸引效应，再用 PA 指标对答案。",
        related: &["gap_bar_20", "h2_l2", "trading_range", "magnet"],
    },

    // ── 四、反转与经典形态 (10) ───────────────────────────────────────────
    GlossaryTerm {
        id: "mtr",
        en: "Major Trend Reversal",
        abbr: "MTR",
        zh: "主要趋势反转",
        alias: "大反转 / HL MTR / LH MTR",
        category: GlossaryCategory::Reversals,
        summary: "原有趋势先被强力破位，再回测极值失败后形成的完整反转结构。",
        detail: "Al Brooks 认为真正可靠的反转几乎都遵循三步：① 出现足够强的反向突破打破原趋势线和 EMA20；② 顺势方试图恢复趋势去测试原极值；③ 测试失败形成更高低点（HL MTR 看涨）或更低高点（LH MTR 看跌），或小双顶/双底。",
        chart_cues: "下跌转上涨为例：强阳突破下跌趋势线并站上 EMA20 → 再次回落不破前低（HL）或略微双底 → 收出高质量看涨反转 K 线。",
        trading_tips: "MTR 的胜率通常约 40%，但一旦成功盈亏比往往达 2:1~4:1 以上，交易者方程为正！切记不要在“第一步破线”还没发生前就抢跑抄底。",
        related: &["dt_db", "head_and_shoulders", "traders_equation", "reversal_bar"],
    },
    GlossaryTerm {
        id: "wedge",
        en: "Wedge (Top / Bottom / Flag)",
        abbr: "Wedge",
        zh: "楔形（顶 / 底 / 旗形）",
        alias: "三推形态 / Three Pushes",
        category: GlossaryCategory::Reversals,
        summary: "连续三次同向推动但每次突破幅度减弱，动能逐渐耗尽的反转/回调形态。",
        detail: "楔形是价格行为学里最常见的反转结构之一，广义上不需要严格画成收敛三角，只要能清晰数出三段同向推动（3 Pushes）即可。上升楔形（顶）多见空头反扑，下降楔形（底）多见多头介入；若在主趋势中反向出现，就是极佳的顺势楔形旗形（H3/L3）。",
        chart_cues: "连续 3 个不断抬高（或降低）的波峰/波谷，但每次新高/新低的突破斜率趋缓、影线增多，伴随成交/动能减弱。",
        trading_tips: "楔形发生反转后，经典第一目标位是回到楔形起点（Start of the Wedge），至少预期一段两段式十根 K 线（TBTL）的反向调整。",
        related: &["parabolic_wedge", "h3_l3", "tbtl", "exhaustion_bar"],
    },
    GlossaryTerm {
        id: "parabolic_wedge",
        en: "Parabolic Wedge",
        abbr: "PW",
        zh: "抛物线楔形",
        alias: "加速三推高潮",
        category: GlossaryCategory::Reversals,
        summary: "斜率越推越陡峭、呈加速抛物线状的三推高潮反转形态。",
        detail: "普通楔形的推动力量是逐渐减弱的，而抛物线楔形则相反：第二推比第一推更急，第三推呈垂直喷射状极度远离 EMA20。它代表着情绪化的抢购/恐慌抛售高潮，资金迅速透支后往往引发剧烈回撤。",
        chart_cues: "K 线实体越来越大、斜率指数级上翘或下坠，远超 EMA20 正常乖离，第三推常以长影线或巨大耗尽柱收尾。",
        trading_tips: "抛物线楔形末端风险极高，绝不可追单！但也需等出现明显强反向 K 线（卖压/买压确认）后再轻仓试空/试多，避免被疯狂惯性扫损。",
        related: &["wedge", "climax_bar", "exhaustion_gap", "tbtl"],
    },
    GlossaryTerm {
        id: "dt_db",
        en: "Double Top / Double Bottom",
        abbr: "DT/DB",
        zh: "双顶 / 双底（含微双顶微双底）",
        alias: "M 头 / W 底 / Micro DT·DB",
        category: GlossaryCategory::Reversals,
        summary: "价格两次测试同一支撑/阻力价位均遭拒绝，形成反转或顺势旗形。",
        detail: "双顶（DT）与双底（DB）既可以是大周期反转形态（如 MTR 的右侧确认），也可以是趋势中短短 2~5 根 K 线构成的微型双底牛旗/微双顶熊旗（Micro DT/DB）。绝大多数 MTR 在本质上都可以归结为变形的 DT/DB。",
        chart_cues: "两次波峰/波谷高度大致相近（不要求分毫不差，允许轻微假突破扫损），第二次测试处出现明显反转信号 K 线。",
        trading_tips: "方方土常提醒：双底不一定要完全齐平，略高（HL）代表买盘更急，略低（扫流动性）若迅速拉回往往爆发力更强。",
        related: &["mtr", "h2_l2", "failed_breakout", "reversal_bar"],
    },
    GlossaryTerm {
        id: "final_flag",
        en: "Final Flag",
        abbr: "FF",
        zh: "最终旗形",
        alias: "末期旗形 / 最后整理",
        category: GlossaryCategory::Reversals,
        summary: "趋势后期出现的水平紧密旗形，顺势突破后往往迅速失败并引发大反转。",
        detail: "当一段趋势运行时间很长后，出现一个明显横盘的紧密整理区间（如 TTR 或 ii 组合）。虽然顺势方努力再创一次新高/新低，但此时它已经吸引不到新的追涨盘，反而成为多头获利了结、空头伏击的磁铁陷阱。",
        chart_cues: "出现在多腿推进后期、远离趋势起点，旗形呈水平箱体而非倾斜回撤，突破后 1~5 根内即被砸回箱体并击穿另一侧。",
        trading_tips: "最终旗形被假突破拉回时，第一目标位通常是回测该最终旗形本身甚至更深的通道起点；看到晚期的水平小箱体要随时准备锁利。",
        related: &["failed_breakout", "ii_iii_ioi", "tight_trading_range", "mtr"],
    },
    GlossaryTerm {
        id: "failed_breakout",
        en: "Failed Breakout",
        abbr: "FBO",
        zh: "假突破 / 突破失败",
        alias: "2B 反转 / 破位拉回",
        category: GlossaryCategory::Reversals,
        summary: "价格突破关键位后未能延续跟随，迅速折返并触发反向行情。",
        detail: "由于区间内 80% 的突破会失败，假突破本身是交易者最常遇到的高盈亏比机会。一旦突破盘被套、止损单集中触发，价格往往像橡皮筋一样加速甩向另一侧（Opposite Magnet）。",
        chart_cues: "突破 K 线本身留长影线，或紧跟的跟随 K 线（FT）是一根强劲反向大实体，价格重新收回到原区间/趋势线之内。",
        trading_tips: "抓假突破必须看到“拒绝的证据”（如强反向收盘或二段确认），不要在价格正强力突破的瞬间凭主观猜测去挡车。",
        related: &["breakout", "rule_of_80", "bull_bear_trap", "follow_through_bar"],
    },
    GlossaryTerm {
        id: "bull_bear_trap",
        en: "Bull / Bear Trap (2nd Entry Trap)",
        abbr: "TRAP",
        zh: "多头 / 空头陷阱",
        alias: "诱多 / 诱空 / 二次入场陷阱",
        category: GlossaryCategory::Reversals,
        summary: "看似标准的突破或回调信号诱使交易者入场后，迅速反向吞没扫损。",
        detail: "最典型的陷阱发生在“大区间边缘”或“无背景支撑的强逆势环境下”，甚至连表面漂亮的 H2/L2 都可能成为二次入场陷阱。当大量遵循教科书的人在同一价位被套，他们的集中止损就会燃料化反向急拉。",
        chart_cues: "在关键阻力下方刚走出看似不错的阳线诱多突破，随后 1~2 根直接大阴线收在信号 K 低点之下，毫不拖泥带水。",
        trading_tips: "避免陷入陷阱的核心是：① 坚持看左侧大背景；② 一旦发现入场前提被证伪（如大反向柱吞没），果断按计划止损甚至评估反手。",
        related: &["failed_breakout", "context", "final_flag", "premise"],
    },
    GlossaryTerm {
        id: "head_and_shoulders",
        en: "Head and Shoulders",
        abbr: "H&S",
        zh: "头肩顶 / 头肩底",
        alias: "三峰反转（本质是 MTR）",
        category: GlossaryCategory::Reversals,
        summary: "由左肩、创极值的头和未创新高的右肩组成的经典反转形态。",
        detail: "在 Al Brooks 眼中，所有头肩顶/底本质上都是一次主要趋势反转（MTR）：头到右肩之间的反向波段完成了破线，右肩就是未能突破前高的 LH（低高点）或 HL（高低点）。它也可以失败演变为连续旗形。",
        chart_cues: "三个依次排列的波峰，中间最高，左右两个波峰大致在同一水平区域，下方连接颈线（Neckline）。",
        trading_tips: "不必死等颈线跌破才动作，在右肩形成明确反转信号 K 线时即可结合 MTR 逻辑提前评估盈亏比；若颈线破位后拉回，则警惕形态失败。",
        related: &["mtr", "dt_db", "measured_move"],
    },
    GlossaryTerm {
        id: "triangle",
        en: "Contracting / Expanding Triangle",
        abbr: "TRI",
        zh: "收敛 / 扩散三角形",
        alias: "三角形整理 / 扩张喇叭口",
        category: GlossaryCategory::Reversals,
        summary: "收敛三角振幅递减酝酿突破；扩散三角波动递增易双向扫损。",
        detail: "收敛三角形（一般至少 4~5 个转折点）属于典型的突破模式（BOM），代表多空不断压缩分歧即将选择方向。扩散三角形（Expanding Triangle）则代表多空情绪失控、不断扫掉前高前低止损，实际交易难度极高。",
        chart_cues: "收敛：高点渐低、低点渐高；扩散：高点不断更高、低点不断更低，常伴随外包 K 线（OB）。",
        trading_tips: "收敛三角等待强实体突破与跟随后再顺势跟进；遇到扩散三角时缩小仓位，只在边缘出现明确假突破信号时快进快出。",
        related: &["bom", "ii_iii_ioi", "outside_up_down", "trading_range"],
    },
    GlossaryTerm {
        id: "tbtl",
        en: "Ten Bars Two Legs",
        abbr: "TBTL",
        zh: "十根 K 线两段式修正",
        alias: "高潮后标准修正预期",
        category: GlossaryCategory::Reversals,
        summary: "强反转、楔形或高潮结束后，市场最起码的修正时间和空间预期。",
        detail: "当一段趋势出现明显楔形、破趋势线或买/卖高潮后，并不意味着一定会立刻彻底翻转成反向大趋势，但它大概率会进入至少约 10 根 K 线、且包含两段反向波动（TBTL）的调整或交易区间。",
        chart_cues: "破线/高潮后观察后续 10 根以上 K 线的走势，通常呈现 Leg 1 → 反向小反弹 → Leg 2。",
        trading_tips: "当你逆势抓高潮反转时，不要一开始就幻想吃满 10 倍盈亏比；以 TBTL 两段回落或 EMA20 作为合理的第一止盈目标。",
        related: &["wedge", "climax_bar", "two_legged_pb", "scalp_vs_swing"],
    },

    // ── 五、缺口与等距测量 (8) ────────────────────────────────────────────
    GlossaryTerm {
        id: "micro_gap",
        en: "Gap & Micro Gap",
        abbr: "GAP",
        zh: "缺口与微缺口",
        alias: "价差缺口 / 未回补空间",
        category: GlossaryCategory::GapsAndTargets,
        summary: "K 线之间留下的未成交/未重叠真空区域，体现强烈的单边失衡。",
        detail: "传统跳空缺口在 24/7 加密合约中较少见，但 Al Brooks 的微缺口（Micro Gap）极为常见：例如上升中，第 i+1 根 K 线的最低点高于第 i-1 根 K 线的最高点，中间没有被回补的空白带就是微缺口（概念上与 ICT 的 FVG 高度相似！）。",
        chart_cues: "连续 3 根 K 线中，第 1 根极值与第 3 根极值之间存在未重叠缝隙；可开启本工具 FVG 指标对照观察。",
        trading_tips: "微缺口若始终保持开启（Open），说明趋势仍极强；一旦微缺口被完全回补，往往意味着市场从强突破降级为通道或区间。",
        related: &["body_gap", "breakaway_gap", "measuring_gap", "exhaustion_gap"],
    },
    GlossaryTerm {
        id: "body_gap",
        en: "Body Gap",
        abbr: "BG",
        zh: "实体缺口",
        alias: "实体间断",
        category: GlossaryCategory::GapsAndTargets,
        summary: "影线虽有重叠，但前后 K 线的实体之间仍留有明显空白距离。",
        detail: "即使影线勉强碰到了前高/前低，只要收盘与开盘价构成的实体区间仍远远高于/低于左侧突破位，依然具备“实体缺口”的强趋势含义。Al Brooks 认为看重实体远比纠结一根毛刺影线更重要。",
        chart_cues: "第 3 根 K 线实体底部高于第 1 根 K 线实体顶部（多头），即使影线略微相交。",
        trading_tips: "在波动剧烈的合约市场，插针影线非常普遍；用实体缺口评估突破质量能过滤大量假信号。",
        related: &["micro_gap", "breakaway_gap", "trend_bar"],
    },
    GlossaryTerm {
        id: "breakaway_gap",
        en: "Breakaway Gap",
        abbr: "BAG",
        zh: "突破缺口",
        alias: "启动缺口",
        category: GlossaryCategory::GapsAndTargets,
        summary: "趋势刚刚脱离交易区间时留下的未回补缺口，常标志着主行情起点。",
        detail: "当价格打破长时间震荡箱体或重要结构，并迅速在突破位上方留下缺口且长期不回头回补时，就构成了突破缺口。它说明机构决心坚定，不愿给空仓者重新以低价上车的机会。",
        chart_cues: "出现在长期横盘或大底部刚结束的第一波强趋势 K 线上，随后回调往往停在缺口上方附近。",
        trading_tips: "在出现突破缺口后，顺势回调至缺口边缘（BO PB）是极其优质的中线波段介入机会。",
        related: &["measuring_gap", "exhaustion_gap", "breakout", "bo_pb"],
    },
    GlossaryTerm {
        id: "measuring_gap",
        en: "Measuring Gap",
        abbr: "MG",
        zh: "测量缺口 / 中继缺口",
        alias: "中段缺口（预示等距目标）",
        category: GlossaryCategory::GapsAndTargets,
        summary: "位于趋势中段的缺口，往往恰好落在整波行情 50% 中点附近。",
        detail: "测量缺口通常出现在趋势已经启动一段后的二次加速突破上。经验上，如果缺口保持开启，趋势往往还会再运行一段与“缺口之前涨幅/跌幅”相等的距离（Measured Move）。",
        chart_cues: "趋势中段出现大趋势柱加速，回调未回补缺口便继续同向推进，缺口居中。",
        trading_tips: "用测量缺口投射目标位（如前段高点→缺口中点 = 缺口中点→目标位），能帮助你避免在半山腰过早止盈。",
        related: &["measured_move", "breakaway_gap", "exhaustion_gap", "micro_gap"],
    },
    GlossaryTerm {
        id: "exhaustion_gap",
        en: "Exhaustion Gap",
        abbr: "EG",
        zh: "耗尽缺口 / 竭尽缺口",
        alias: "衰竭缺口",
        category: GlossaryCategory::GapsAndTargets,
        summary: "趋势末端冲刺留下的缺口，但很快被反向价格行为彻底回补关闭。",
        detail: "在事发当下，耗尽缺口长得和测量缺口几乎一模一样。唯一可靠的区别是“后续是否迅速被回补关闭”。如果缺口出现后 1~5 根 K 线内就被大反向实体吞没，它就从测量缺口降格为耗尽缺口，暗示短期顶部/底部可能已形成。",
        chart_cues: "出现在持续 20~40 根以上的趋势末期，伴随巨大高潮 K 线，随后迅速出现反向强 K 线回补缺口。",
        trading_tips: "所以不要死猜当下是测量还是耗尽，要跟踪缺口是否保持开启！缺口被强力关闭就是多头/空头力竭的客观信号。",
        related: &["measuring_gap", "exhaustion_bar", "climax_bar", "parabolic_wedge"],
    },
    GlossaryTerm {
        id: "measured_move",
        en: "Measured Move",
        abbr: "MM",
        zh: "等距测量目标",
        alias: "1:1 目标 / AB=CD / L1=L2",
        category: GlossaryCategory::GapsAndTargets,
        summary: "利用前一段波动幅度或箱体高度 1:1 投射下一阶段潜在目标位。",
        detail: "价格行为学最常用的客观止盈标尺有三种：① 突破箱体高度 1:1 翻倍；② Leg 1 = Leg 2（回调前后的等距腿）；③ 缺口/突破 K 线中点翻倍。因为大量量化程序与机构都会关注这些等距位，目标处经常出现获利了结与短暂反转。",
        chart_cues: "可用左侧「测距尺」或「矩形」工具等高复制，观察价格抵达 1:1 位置时是否出现长影线或横盘停顿。",
        trading_tips: "不必死磕 100% 精确到位，通常在 MM 目标前一点点分批落袋（例如留 10% 缓冲空间）更容易稳定兑现利润。",
        related: &["measuring_gap", "magnet", "two_legged_pb", "scalp_vs_swing"],
    },
    GlossaryTerm {
        id: "magnet",
        en: "Magnet",
        abbr: "MAG",
        zh: "磁铁效应（关键目标位）",
        alias: "流动性目标 / 吸引力价位",
        category: GlossaryCategory::GapsAndTargets,
        summary: "对价格产生明显吸引力的关键支撑阻力、前高低点、EMA20 或等距目标位。",
        detail: "在价格接近重要前高/前低、整点关口、测量目标（MM）、缺口边界或 EMA20 时，由于大量止损单、止盈单和挂单聚集，价格往往会像被磁铁吸过去一样加速触碰这些价位后再决定反转或突破。",
        chart_cues: "价格离关键高/低点或 MM 仅剩 1~2 根 K 线距离时，常常突然加速收出一根大实体去精确触碰。",
        trading_tips: "尽量不要把开仓止损正好放在明显磁铁上（易被扫掉），也不要在离反向磁铁极近的位置追单（盈利空间太窄）。",
        related: &["vacuum_test", "measured_move", "ema20", "bo_test"],
    },
    GlossaryTerm {
        id: "vacuum_test",
        en: "Vacuum Test",
        abbr: "VAC",
        zh: "真空测试",
        alias: "真空急拉 / 真空急砸",
        category: GlossaryCategory::GapsAndTargets,
        summary: "临近强支撑/阻力时另一方主动撤单让路，导致价格飞速冲向边界。",
        detail: "很多新手看到价格猛冲向箱体顶底就以为要大突破了，其实常常恰恰相反：空头故意不在半山腰卖，而是撤单把价格让给多头快速拉到前高阻力（磁铁）处，再集中重仓砸盘。真空测试本质是“加速抵达后反转”。",
        chart_cues: "区间内部突然出现 1~3 根越来越大的加速 K 线直奔区间边界，但刚触碰边界立即滞涨收影线并失去跟随。",
        trading_tips: "在交易区间里，越是猛烈冲向边界的加速线越要警惕真空测试，先看边界是否有强跟随再决定顺突破还是做假突破。",
        related: &["magnet", "trading_range", "failed_breakout", "rule_of_80"],
    },

    // ── 六、交易方程与仓位管理 (8) ────────────────────────────────────────
    GlossaryTerm {
        id: "traders_equation",
        en: "Trader's Equation",
        abbr: "TE",
        zh: "交易者方程",
        alias: "正期望数学公式",
        category: GlossaryCategory::TradeManagement,
        summary: "只有当（胜率 × 盈利）>（败率 × 亏损）时，一笔交易才值得执行。",
        detail: "Al Brooks 认为价格行为学的底层是概率与数学，而不是水晶球预测。若胜率只有 40%（如反转 MTR），则至少需要 2:1 以上的盈亏比（0.4×2 > 0.6×1）才具有正期望；若胜率高达 60%（如强顺势剥头皮），则 1:1 甚至略小也能长期盈利。",
        chart_cues: "结合左侧「做多/做空盈亏比框」工具实时估算入场、止损、目标之间的 R 倍数，再结合当前背景诚实评估胜率。",
        trading_tips: "永远不存在“高胜率 + 超大盈亏比 + 极窄止损”的圣杯组合！市场会自动在三者间平衡：放宽止损提升胜率，收紧止损降低胜率。",
        related: &["scalp_vs_swing", "initial_vs_actual_risk", "wide_vs_tight_stop", "mtr"],
    },
    GlossaryTerm {
        id: "scalp_vs_swing",
        en: "Scalp vs Swing",
        abbr: "S/SW",
        zh: "剥头皮 vs 波段",
        alias: "短线快进快出 vs 顺势拿大单",
        category: GlossaryCategory::TradeManagement,
        summary: "剥头皮追求高胜率快取 1R 利润；波段追求 2R+ 盈亏比忍受回调。",
        detail: "Scalp 通常要求胜率 60% 以上，目标往往小于或等于初始风险，适合交易区间或弱势震荡；Swing 要求明确趋势或高盈亏比反转结构，容许中途回调，用 2:1~4:1 的大收益弥补 40%~50% 的胜率。",
        chart_cues: "区间与宽通道边缘偏 Scalp；强突破（BO）、紧密通道、高质量 H2/L2 与成功 MTR 更适合 Swing。",
        trading_tips: "新手切忌“入场想着做波段，浮盈一点就吓得平掉变剥头皮；浮亏了又不肯止损硬扛成波段”。入场前必须定好模式。",
        related: &["traders_equation", "blshs", "measured_move", "breakeven_stop"],
    },
    GlossaryTerm {
        id: "premise",
        en: "Premise",
        abbr: "PRM",
        zh: "交易前提",
        alias: "开仓逻辑 / 持有依据",
        category: GlossaryCategory::TradeManagement,
        summary: "你开仓时依赖的核心市场假设，一旦被证伪就必须果断离场。",
        detail: "例如你因“上升紧通道回踩 EMA20 的 H2 信号”做多，你的前提就是“多头仍控盘，价格会向上突破前高”。如果随后收出一根巨大的阴线彻底吞没信号 K 并跌破支撑，前提就已经失效，即使还没打到初始止损也可以考虑提前减仓或平仓。",
        chart_cues: "紧盯入场后的 1~3 根 K 线：是否出现预期中的推进或健康停顿，而非大实体反向突破。",
        trading_tips: "养成复盘写一句“前提”的习惯。赚钱但违背前提的交易是坏习惯；按前提严格止损的交易是好执行。",
        related: &["entry_bar", "follow_through_bar", "bull_bear_trap", "initial_vs_actual_risk"],
    },
    GlossaryTerm {
        id: "stop_vs_limit_order",
        en: "Stop Order vs Limit Order Entry",
        abbr: "STP/LMT",
        zh: "突破单入场 vs 限价单入场",
        alias: "右侧确认单 vs 左侧接单",
        category: GlossaryCategory::TradeManagement,
        summary: "Stop 单等价格朝有利方向突破再追（高确定性）；Limit 单逆小势低挂接货。",
        detail: "Al Brooks 强烈建议新手从 **Stop Order（突破单）** 起步：比如做多就在信号 K 线高点上方挂买入触发单，让市场先证明动能确实朝你想要的方向移动。Limit 单虽然成本更低、赔率更好，但需要老练的区间阅读能力和宽止损/分批加仓心理承受力。",
        chart_cues: "Stop 单适合强突破、BO PB、H2/L2；Limit 单常被机构用于交易区间边界或强趋势回踩前 K 低点低吸。",
        trading_tips: "不要在强单边突破中逆势挂 Limit 单抄底！在回放练习里优先用 Stop 单思路严格配合信号 K 线练扎实。",
        related: &["signal_bar", "scale_in", "wide_vs_tight_stop", "trading_range"],
    },
    GlossaryTerm {
        id: "initial_vs_actual_risk",
        en: "Initial Risk vs Actual Risk",
        abbr: "IR/AR",
        zh: "初始风险 vs 实际风险",
        alias: "挂单止损距离 vs 实际最大回撤",
        category: GlossaryCategory::TradeManagement,
        summary: "初始风险是开仓设定的止损距离；实际风险是行情走完前实际浮亏的最大幅度。",
        detail: "在强突破行情中，如果你在突破高点买收（Buy the Close），初始止损可能被迫放在很远的突破腿起点（IR 很大），但市场很强几乎不怎么回调就继续飙升，实际最小回撤（AR）可能很小。大资金往往按 AR 评估真实盈亏比，但新手仍须严守 IR 计算仓位！",
        chart_cues: "对比入场线到“理论安全止损位”的距离（IR），与入场后价格实际逆向波动的最低/最高点（AR）。",
        trading_tips: "下单前永远以初始风险（IR）控制仓位大小（例如固定单笔亏损 1%~2% 或固定 USDT 风险），保证哪怕极端扫损也不会重伤。",
        related: &["traders_equation", "wide_vs_tight_stop", "buy_sell_close"],
    },
    GlossaryTerm {
        id: "breakeven_stop",
        en: "Breakeven Stop",
        abbr: "BE",
        zh: "保本止损",
        alias: "推保本 / 移动至成本价",
        category: GlossaryCategory::TradeManagement,
        summary: "行情脱离成本并走出明显推进后，将止损移至开仓价保护本金。",
        detail: "保本止损能极大缓解心理压力，但也容易被正常回踩（如突破测试 BO Test）扫出场后再大涨。正确的推保本时机通常是在“强突破创出新高并出现良好跟随之后”，而不是刚浮盈几跳就急着保本。",
        chart_cues: "待价格走出至少 1R 以上空间并完成一次明确结构突破，再将止损移至入场价或新形成的回调低点下方。",
        trading_tips: "新手常把“害怕利润回吐”当成推保本的理由，结果反复被扫。问自己一句：如果此刻我是空仓，我愿意在这里止损吗？",
        related: &["bo_test", "scalp_vs_swing", "premise"],
    },
    GlossaryTerm {
        id: "scale_in",
        en: "Scale In",
        abbr: "SI",
        zh: "分批加仓",
        alias: "金字塔顺势加仓 / 均价加仓",
        category: GlossaryCategory::TradeManagement,
        summary: "在总风险受控前提下，分多笔介入同一笔交易（顺势加仓或区间补仓）。",
        detail: "机构极少一把梭哈。顺势加仓是在突破确认、H1/H2 或 20GB 出现后追加仓位并抬高整体止损；逆势补仓（如在区间里买更低价）仅适合极高胜率背景且必须事先预留宽止损空间和总仓位上限。",
        chart_cues: "第一笔在早期强突破/信号 K 处小仓位试错，第二笔在 BO PB 或 H2 确认后补足。",
        trading_tips: "新手严格禁止“无计划的亏损死扛补仓”！只练习“小仓位试仓 + 浮盈顺势确认加仓”。",
        related: &["stop_vs_limit_order", "wide_vs_tight_stop", "initial_vs_actual_risk"],
    },
    GlossaryTerm {
        id: "wide_vs_tight_stop",
        en: "Wide Stop vs Tight Stop",
        abbr: "WS/TS",
        zh: "宽止损 vs 窄止损",
        alias: "结构止损 vs 信号 K 止损",
        category: GlossaryCategory::TradeManagement,
        summary: "窄止损提高单笔赔率但易被噪音扫出；宽止损容错高但要求轻仓。",
        detail: "价格行为学强调止损应放在“交易前提彻底失效的结构点”，而不是随意拍脑袋定固定点数。波动率放大或处于高潮阶段时，窄止损被扫的概率极高；此时要么缩小仓位用宽止损，要么干脆放弃交易等待波动收敛。",
        chart_cues: "信号 K 极值外是常用窄止损；前波段起点/区间外沿是结构宽止损。",
        trading_tips: "记住仓位公式：仓位大小 = 单笔最大允许亏损 ÷ 止损距离。宽止损不等于亏更多的钱，只等于开更小的仓位。",
        related: &["traders_equation", "initial_vs_actual_risk", "premise"],
    },

    // ── 七、方方土高频实战理念与口诀 (6) ──────────────────────────────────
    GlossaryTerm {
        id: "rule_of_80",
        en: "80% Inertia Rule",
        abbr: "80%",
        zh: "80% 惯性原则",
        alias: "方方土核心口诀：趋势难转、区间难破",
        category: GlossaryCategory::FangFangTu,
        summary: "强趋势里 80% 的反转尝试会失败；交易区间里 80% 的突破尝试会失败。",
        detail: "这是 Al Brooks 反复强调、方方土在课程里高频总结的“市场惯性定律”。市场具有极强的自我维持惯性：只要没有出现决定性的强破位和跟随，趋势通常会继续保持趋势（反转尝试变成顺势旗形），区间通常会继续保持区间（突破尝试变成假突破）。",
        chart_cues: "趋势中逆势大阴线/锤子线经常只是回调；区间边缘的大阳线/大阴线经常紧跟反向吞没。",
        trading_tips: "每天打开图表先背一遍：趋势中少逆势，区间中少追单。顺着惯性做那 80%，而不是赌那 20%。",
        related: &["market_cycle", "trading_range", "failed_breakout", "always_in"],
    },
    GlossaryTerm {
        id: "buy_sell_close",
        en: "Buy the Close / Sell the Close",
        abbr: "BTC/STC",
        zh: "买收 / 卖收",
        alias: "顺势追收（强突破激进手法）",
        category: GlossaryCategory::FangFangTu,
        summary: "在极强突破中，不等回调直接在大阳线收盘买进（BTC）或大阴线收盘卖出（STC）。",
        detail: "当市场出现连续大实体趋势 K 线且完全不给回调机会时，聪明钱会直接在趋势 K 线收盘瞬间市价顺势追进。他们预期即便立刻小幅回撤，也会有大量踏空资金托底，至少会走出一段跟随或回到进场价附近允许保本。",
        chart_cues: "连续 2~3 根饱满同色实体 K 线收在极值、突破重要水平并远离重叠区，且 EMA20 陡峭发散。",
        trading_tips: "新手用 BTC/STC 务必控制小仓位并把初始止损放到合理结构位（如突破腿起点），一旦出现明显大反向跟随 K 线就及时评估离场。",
        related: &["breakout", "always_in", "shaved_bar", "initial_vs_actual_risk"],
    },
    GlossaryTerm {
        id: "blshs",
        en: "Buy Low, Sell High, Scalp",
        abbr: "BLSHS",
        zh: "低买高卖做剥头皮",
        alias: "区间交易铁律",
        category: GlossaryCategory::FangFangTu,
        summary: "处于交易区间或宽通道时，仅在低位买、高位卖，并及时止盈落袋。",
        detail: "BLSHS 是 Al Brooks 对交易区间最精炼的行动指南。由于区间内缺乏长期单边延续，幻想在区间中部追多吃大趋势往往会被反复来回打脸。必须强迫自己只在下 1/3 找看涨反转信号做多，在上 1/3 找看跌信号做空，目标设在区间中轴或对边。",
        chart_cues: "把当前交易区间水平三等分：底部 1/3 专注买，顶部 1/3 专注卖，中间 1/3 尽量观望不手痒。",
        trading_tips: "方方土经常提醒新手：觉得行情难做、总被打止损，十有八九是在区间中间 1/3 区域开了太多无意义的仓位。",
        related: &["trading_range", "broad_channel", "scalp_vs_swing", "rule_of_80"],
    },
    GlossaryTerm {
        id: "strong_vs_weak_bo",
        en: "Strong vs Weak Breakout",
        abbr: "S/W BO",
        zh: "强突破 vs 弱突破判定",
        alias: "方方土突破打分法",
        category: GlossaryCategory::FangFangTu,
        summary: "从实体占比、收盘位置、影线长度、是否重叠及跟随 K 线综合评估突破质量。",
        detail: "并非所有穿过前高的 K 线都算有效突破。强突破通常满足：① 实体大且占整根 60%+；② 收盘靠近极值；③ 影线短；④ 后续有同色跟随 K 线（FT）；⑤ 形成微缺口/远离原区间。只靠长上影刺破的往往是弱突破（大概率反转）。",
        chart_cues: "用肉眼同时扫视“突破 K 线本身 + 左侧阻力 + 右侧 1~2 根跟随 K 线”，三者共振才算高分强突破。",
        trading_tips: "把“看到突破先停顿 1 根看跟随”练成肌肉记忆，能帮新手直接躲掉大半诱多诱空陷阱。",
        related: &["breakout", "follow_through_bar", "failed_breakout", "shaved_bar"],
    },
    GlossaryTerm {
        id: "two_reasons",
        en: "Two Reasons to Enter",
        abbr: "2R",
        zh: "双重理由入场",
        alias: "方方土过滤法则 / 多重共振",
        category: GlossaryCategory::FangFangTu,
        summary: "每次下单至少同时找到两个独立支持理由（如背景 + 信号/位置），拒绝单薄开仓。",
        detail: "新手容易仅凭“这里有根阳线”或“我觉得跌多了”就冲动下单。要求自己找到至少两个客观依据——例如“① 上升趋势回踩 EMA20 支撑（位置/背景）+ ② 走出高质量 H2 双底收阳（信号/计数）”——能大幅提高交易质量并过滤情绪单。",
        chart_cues: "常用共振组合：EMA20 + H2/L2、突破位回测 + BO PB、区间边缘 + 假突破双顶/双底、楔形三推 + 强反转 K。",
        trading_tips: "复盘回放时，每当想画一个盈亏比仓位框，先在心里念出你的“两个理由”；如果凑不齐两个，就继续按下一根 K 线观望。",
        related: &["context", "signal_bar", "h2_l2", "gap_bar_20"],
    },
    GlossaryTerm {
        id: "bom",
        en: "Breakout Mode",
        abbr: "BOM",
        zh: "突破模式",
        alias: "多空 50/50 蓄势待发",
        category: GlossaryCategory::FangFangTu,
        summary: "价格极度收敛、向上向下突破概率均约 50%，等待方向揭晓后跟随。",
        detail: "典型表现为收敛三角形、连续内包（ii/iii/ioi）、紧密交易区间（TTR）或长盘整的开盘区间。Al Brooks 称之为 Breakout Mode：此时提前猜方向本质是抛硬币，但一旦强突破并伴随跟随产生，往往能走出至少等距测量（MM）的大行情。",
        chart_cues: "波动率肉眼可见地持续收缩、K 线越走越小并紧紧贴合 EMA20。",
        trading_tips: "突破模式里切忌反复小止损猜方向；耐心等第一波强突破+跟随确认，或者出现首次假突破后反向爆发再出手。",
        related: &["tight_trading_range", "ii_iii_ioi", "triangle", "barbwire"],
    },
];

pub fn find_term(id: &str) -> Option<&'static GlossaryTerm> {
    TERMS.iter().find(|t| t.id == id)
}

pub fn filter_terms(query: &str, category: GlossaryCategory) -> Vec<&'static GlossaryTerm> {
    let q = query.trim().to_lowercase();
    let tokens: Vec<&str> = q.split_whitespace().collect();

    let mut scored: Vec<(u8, usize, &'static GlossaryTerm)> = Vec::new();
    for (idx, term) in TERMS.iter().enumerate() {
        if category != GlossaryCategory::All && term.category != category {
            continue;
        }
        if tokens.is_empty() {
            scored.push((0, idx, term));
            continue;
        }
        let id_l = term.id.to_lowercase();
        let abbr_l = term.abbr.to_lowercase();
        let en_l = term.en.to_lowercase();
        let zh_l = term.zh.to_lowercase();
        let alias_l = term.alias.to_lowercase();
        let sum_l = term.summary.to_lowercase();
        let det_l = term.detail.to_lowercase();
        let cue_l = term.chart_cues.to_lowercase();
        let tip_l = term.trading_tips.to_lowercase();

        let all_match = tokens.iter().all(|tok| {
            id_l.contains(tok)
                || abbr_l.contains(tok)
                || en_l.contains(tok)
                || zh_l.contains(tok)
                || alias_l.contains(tok)
                || sum_l.contains(tok)
                || det_l.contains(tok)
                || cue_l.contains(tok)
                || tip_l.contains(tok)
        });
        if !all_match {
            continue;
        }

        let rank = if abbr_l == q || id_l == q || en_l == q || zh_l == q {
            0
        } else if abbr_l.contains(&q) || en_l.starts_with(&q) || zh_l.starts_with(&q) {
            1
        } else if en_l.contains(&q) || zh_l.contains(&q) || alias_l.contains(&q) {
            2
        } else if sum_l.contains(&q) {
            3
        } else {
            4
        };
        scored.push((rank, idx, term));
    }
    scored.sort_by_key(|(rank, idx, _)| (*rank, *idx));
    scored.into_iter().map(|(_, _, t)| t).collect()
}

#[derive(Default)]
pub struct GlossaryState {
    pub open: bool,
    pub query: String,
    pub focus_search: bool,
    pub category: GlossaryCategory,
    pub selected_id: Option<&'static str>,
    history: Vec<&'static str>,
}

impl GlossaryState {
    pub fn navigate_to(&mut self, next_id: &'static str) {
        if let Some(cur) = self.selected_id {
            if cur != next_id {
                self.history.push(cur);
            }
        }
        self.selected_id = Some(next_id);
    }

    pub fn back_to_list(&mut self) {
        self.selected_id = None;
        self.history.clear();
    }

    pub fn step_back(&mut self) {
        self.selected_id = self.history.pop();
    }

    pub fn open_term(&mut self, term_id: &'static str) {
        self.open = true;
        self.focus_search = false;
        self.category = GlossaryCategory::All;
        if find_term(term_id).is_some() {
            self.navigate_to(term_id);
        }
    }
}

fn detail_section_card(
    ui: &mut egui::Ui,
    title: &str,
    body: &str,
    accent_bar: Option<Color32>,
    palette: &ThemePalette,
) {
    let fill = if accent_bar.is_some() {
        palette.active_fill
    } else {
        palette.surface_bg
    };
    let resp = Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(11.0, 9.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(11.0)
                    .strong()
                    .color(if accent_bar.is_some() {
                        palette.active_text
                    } else {
                        palette.text_secondary
                    }),
            );
            ui.add_space(3.0);
            ui.label(RichText::new(body).size(12.0).color(palette.text_primary));
        })
        .response;
    if let Some(bar_col) = accent_bar {
        let bar_r = Rect::from_min_max(
            Pos2::new(resp.rect.left(), resp.rect.top() + 8.0),
            Pos2::new(resp.rect.left() + 3.0, resp.rect.bottom() - 8.0),
        );
        ui.painter()
            .rect_filled(bar_r, Rounding::same(1.5), bar_col);
    }
}

fn render_glossary_body(
    ui: &mut egui::Ui,
    state: &mut GlossaryState,
    palette: &ThemePalette,
    close: &mut bool,
) -> Option<egui::Id> {
    // Header
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        draw_glossary_icon(ui.painter(), ir, palette.active_text);
        ui.label(
            RichText::new("Price Action 术语速查")
                .size(13.5)
                .strong()
                .color(palette.text_primary),
        );
        Frame::none()
            .fill(palette.surface_bg)
            .rounding(Rounding::same(5.0))
            .inner_margin(Margin::symmetric(5.0, 1.5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{} 词", TERMS.len()))
                        .size(10.0)
                        .color(palette.text_secondary),
                );
            });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if top_icon_button(
                ui,
                false,
                "关闭术语速查 (Esc / Ctrl+G)",
                palette,
                draw_close_icon,
            )
            .clicked()
            {
                *close = true;
            }
        });
    });

    ui.add_space(6.0);

    // Search box (pasteable on Android; returns actual TextEdit Response for reliable focus)
    let mut query_changed = false;
    let mut search_input_id = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let search_w =
            (ui.available_width() - if state.query.is_empty() { 0.0 } else { 32.0 }).max(120.0);
        let (input_resp, pasted) = ui
            .allocate_ui_with_layout(
                Vec2::new(search_w, 28.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(search_w);
                    tv_pasteable_input_field_with_response(
                        ui,
                        "glossary_search_input",
                        &mut state.query,
                        "搜英文 / 中文 / 缩写 (如 MTR, H2, 80%)",
                        false,
                        false,
                        palette,
                    )
                },
            )
            .inner;
        search_input_id = Some(input_resp.id);
        if state.focus_search && !ui.is_sizing_pass() {
            #[cfg(not(target_os = "android"))]
            input_resp.request_focus();
            state.focus_search = false;
        }
        if input_resp.changed() || pasted == Some(true) {
            query_changed = true;
        }
        if !state.query.is_empty()
            && top_icon_button(ui, false, "清空搜索", palette, draw_close_icon).clicked()
        {
            state.query.clear();
            #[cfg(not(target_os = "android"))]
            input_resp.request_focus();
        }
    });
    if query_changed && state.selected_id.is_some() {
        state.back_to_list();
    }

    ui.add_space(6.0);

    // Category filter chips
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        for cat in GlossaryCategory::ALL {
            let active = state.category == cat;
            let btn = ui.add(
                egui::Button::new(RichText::new(cat.label()).size(10.8).color(if active {
                    palette.active_text
                } else {
                    palette.text_secondary
                }))
                .fill(if active {
                    palette.active_fill
                } else {
                    palette.surface_bg
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if active {
                        palette.accent.linear_multiply(0.45)
                    } else {
                        palette.border
                    },
                ))
                .rounding(Rounding::same(12.0))
                .min_size(Vec2::new(0.0, 22.0)),
            );
            if btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if btn.clicked() {
                state.category = cat;
                if let Some(sel_id) = state.selected_id {
                    if cat != GlossaryCategory::All
                        && find_term(sel_id).is_some_and(|t| t.category != cat)
                    {
                        state.back_to_list();
                    }
                } else {
                    state.back_to_list();
                }
            }
        }
    });

    ui.add_space(6.0);
    let (div_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(div_r, 0.0, palette.border);
    ui.add_space(6.0);

    // Detail view
    if let Some(term) = state.selected_id.and_then(find_term) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let back_btn = ui.add(
                egui::Button::new(
                    RichText::new("← 返回列表")
                        .size(11.0)
                        .color(palette.text_primary),
                )
                .fill(palette.surface_bg)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .rounding(Rounding::same(6.0))
                .min_size(Vec2::new(0.0, 23.0)),
            );
            if back_btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if back_btn.clicked() {
                state.back_to_list();
            }

            if !state.history.is_empty() {
                let prev_btn = ui.add(
                    egui::Button::new(
                        RichText::new("上一词条")
                            .size(11.0)
                            .color(palette.active_text),
                    )
                    .fill(palette.active_fill)
                    .rounding(Rounding::same(6.0))
                    .min_size(Vec2::new(0.0, 23.0)),
                );
                if prev_btn.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if prev_btn.clicked() {
                    state.step_back();
                }
            }
        });
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("glossary_detail_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                // Title block
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 3.0);
                        ui.label(
                            RichText::new(term.en)
                                .size(15.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        if !term.abbr.is_empty() {
                            Frame::none()
                                .fill(palette.active_fill)
                                .rounding(Rounding::same(4.0))
                                .inner_margin(Margin::symmetric(5.0, 1.5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(term.abbr)
                                            .font(egui::FontId::monospace(10.5))
                                            .strong()
                                            .color(palette.active_text),
                                    );
                                });
                        }
                        Frame::none()
                            .fill(palette.surface_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .rounding(Rounding::same(4.0))
                            .inner_margin(Margin::symmetric(5.0, 1.5))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(term.category.label())
                                        .size(10.0)
                                        .color(palette.text_secondary),
                                );
                            });
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(term.zh)
                            .size(14.0)
                            .strong()
                            .color(palette.accent),
                    );
                    if !term.alias.is_empty() {
                        ui.label(
                            RichText::new(format!("常用别名 / 方方土叫法：{}", term.alias))
                                .size(11.0)
                                .color(palette.text_muted),
                        );
                    }
                });

                detail_section_card(ui, "核心定义", term.summary, Some(palette.accent), palette);
                detail_section_card(ui, "详细原理解析", term.detail, None, palette);
                detail_section_card(
                    ui,
                    "图表识别特征（K 线 & EMA20）",
                    term.chart_cues,
                    None,
                    palette,
                );
                detail_section_card(ui, "实战要点与新手避坑", term.trading_tips, None, palette);

                if !term.related.is_empty() {
                    ui.label(
                        RichText::new("关联术语")
                            .size(11.0)
                            .strong()
                            .color(palette.text_secondary),
                    );
                    let mut jump_to: Option<&'static str> = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                        for &rel_id in term.related {
                            if let Some(rel) = find_term(rel_id) {
                                let label = if rel.abbr.is_empty() {
                                    format!("{} · {}", rel.en, rel.zh)
                                } else {
                                    format!("{} · {}", rel.abbr, rel.zh)
                                };
                                let chip = ui.add(
                                    egui::Button::new(
                                        RichText::new(label).size(11.0).color(palette.active_text),
                                    )
                                    .fill(palette.active_fill)
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(0.0, 23.0)),
                                );
                                if chip.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if chip.clicked() {
                                    jump_to = Some(rel.id);
                                }
                            }
                        }
                    });
                    if let Some(next_id) = jump_to {
                        state.navigate_to(next_id);
                    }
                }
                ui.add_space(10.0);
            });
        return search_input_id;
    }

    // List view
    let matches = filter_terms(&state.query, state.category);
    ui.label(
        RichText::new(format!("匹配 {} 条（点击查看详情）", matches.len()))
            .size(10.8)
            .color(palette.text_muted),
    );
    ui.add_space(4.0);

    if matches.is_empty() {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("未找到匹配的术语")
                    .size(13.0)
                    .color(palette.text_secondary),
            );
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("重置筛选")
                            .size(11.5)
                            .color(palette.active_text),
                    )
                    .fill(palette.active_fill)
                    .rounding(Rounding::same(6.0)),
                )
                .clicked()
            {
                state.query.clear();
                state.category = GlossaryCategory::All;
            }
        });
        return search_input_id;
    }

    let mut picked_id: Option<&'static str> = None;
    egui::ScrollArea::vertical()
        .id_salt("glossary_list_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for term in matches {
                let card_resp = Frame::none()
                    .fill(palette.surface_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(10.0, 8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new(term.en)
                                    .size(12.2)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                            if !term.abbr.is_empty() {
                                Frame::none()
                                    .fill(palette.active_fill)
                                    .rounding(Rounding::same(4.0))
                                    .inner_margin(Margin::symmetric(4.5, 1.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(term.abbr)
                                                .font(egui::FontId::monospace(9.8))
                                                .strong()
                                                .color(palette.active_text),
                                        );
                                    });
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(term.zh).size(11.6).color(palette.accent));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(term.category.label())
                                            .size(9.8)
                                            .color(palette.text_muted),
                                    );
                                },
                            );
                        });
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(term.summary)
                                .size(11.0)
                                .color(palette.text_secondary),
                        );
                    })
                    .response
                    .interact(Sense::click());

                if card_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_stroke(
                        card_resp.rect,
                        Rounding::same(8.0),
                        Stroke::new(1.0_f32, palette.accent.linear_multiply(0.55)),
                    );
                }
                if card_resp.clicked() {
                    picked_id = Some(term.id);
                }
            }
            ui.add_space(8.0);
        });

    if let Some(id) = picked_id {
        state.navigate_to(id);
    }
    search_input_id
}

pub fn render_glossary_panel(
    ctx: &egui::Context,
    state: &mut GlossaryState,
    portrait: bool,
    palette: &ThemePalette,
) {
    if !state.open {
        return;
    }

    let screen = ctx.screen_rect();
    let mut close = false;
    let use_modal = portrait || screen.width() < 760.0;

    if use_modal {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        egui::Area::new(egui::Id::new("glossary_modal_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 96));
                if resp.clicked() {
                    close = true;
                }
            });

        let modal_w = 440.0_f32.min((screen.width() - 20.0).max(280.0));
        let modal_h = 620.0_f32.min((screen.height() - 32.0).max(300.0));
        egui::Window::new("Price Action 术语速查")
            .id(egui::Id::new("glossary_modal_window"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(modal_w, modal_h))
            .frame(
                Frame::none()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border_strong))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::symmetric(12.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.set_min_size(Vec2::new(modal_w - 24.0, modal_h - 20.0));
                ui.set_max_size(Vec2::new(modal_w - 24.0, modal_h - 20.0));
                render_glossary_body(ui, state, palette, &mut close);
            });
    } else {
        egui::SidePanel::right("glossary_drawer")
            .resizable(false)
            .exact_width(360.0)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(palette.panel_bg)
                    .inner_margin(Margin::symmetric(12.0, 10.0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left() - 12.0, rect.top() - 10.0),
                        Pos2::new(rect.left() - 12.0, rect.bottom() + 10.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );
                let search_id = render_glossary_body(ui, state, palette, &mut close);
                let search_was_focused =
                    search_id.is_some_and(|id| ctx.memory(|m| m.had_focus_last_frame(id)));
                if !search_was_focused
                    && !ctx.wants_keyboard_input()
                    && ctx.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    close = true;
                }
            });
    }

    if close {
        state.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_glossary_terms_unique_non_empty_and_valid_links() {
        assert!(
            TERMS.len() >= 60,
            "expected >= 60 terms, got {}",
            TERMS.len()
        );
        let mut ids = HashSet::new();
        for t in TERMS {
            assert!(ids.insert(t.id), "duplicate term id: {}", t.id);
            assert!(!t.en.trim().is_empty(), "empty en for {}", t.id);
            assert!(!t.zh.trim().is_empty(), "empty zh for {}", t.id);
            assert!(!t.summary.trim().is_empty(), "empty summary for {}", t.id);
            assert!(!t.detail.trim().is_empty(), "empty detail for {}", t.id);
            assert!(
                !t.chart_cues.trim().is_empty(),
                "empty chart_cues for {}",
                t.id
            );
            assert!(
                !t.trading_tips.trim().is_empty(),
                "empty trading_tips for {}",
                t.id
            );
            assert_ne!(t.category, GlossaryCategory::All);
        }
        for t in TERMS {
            for &rel in t.related {
                assert!(
                    find_term(rel).is_some(),
                    "broken related link '{}' in term '{}'",
                    rel,
                    t.id
                );
            }
        }
    }

    #[test]
    fn test_glossary_search_and_category_filter() {
        let mtr = filter_terms("MTR", GlossaryCategory::All);
        assert!(!mtr.is_empty());
        assert_eq!(mtr[0].id, "mtr");

        let gb = filter_terms("20gb", GlossaryCategory::All);
        assert!(!gb.is_empty());
        assert_eq!(gb[0].id, "gap_bar_20");

        let wedge = filter_terms("楔形", GlossaryCategory::Reversals);
        assert!(wedge.iter().any(|t| t.id == "wedge"));

        let bw = filter_terms("铁丝网", GlossaryCategory::MarketCycle);
        assert!(bw.iter().any(|t| t.id == "barbwire"));

        let fft_buy = filter_terms("买收", GlossaryCategory::FangFangTu);
        assert!(fft_buy.iter().any(|t| t.id == "buy_sell_close"));

        let fft_80 = filter_terms("80%", GlossaryCategory::All);
        assert!(fft_80.iter().any(|t| t.id == "rule_of_80"));

        let multi = filter_terms("ema20 h2", GlossaryCategory::BarCounting);
        assert!(multi.iter().any(|t| t.id == "h2_l2"));

        assert!(filter_terms("不存在的术语XYZ", GlossaryCategory::All).is_empty());
    }

    #[test]
    fn test_glossary_search_input_focus_hitbox_modal_and_ime() {
        let palette = ThemePalette::dark();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 860.0));
        let base_raw = egui::RawInput {
            screen_rect: Some(screen),
            focused: true,
            ..Default::default()
        };

        // 1. Desktop SidePanel: auto-focus, multi-step typing (empty -> non-empty), and IME commit
        let ctx = egui::Context::default();
        crate::theme::apply_egui_theme(&ctx, crate::theme::ThemeMode::Dark);
        let mut state = GlossaryState {
            open: true,
            focus_search: true,
            ..Default::default()
        };
        let _ = ctx.run(base_raw.clone(), |ctx| {
            render_glossary_panel(ctx, &mut state, false, &palette);
        });
        assert!(
            ctx.wants_keyboard_input(),
            "SidePanel search should auto-focus"
        );

        let mut r_t1 = base_raw.clone();
        r_t1.events = vec![egui::Event::Text("M".to_string())];
        let _ = ctx.run(r_t1, |ctx| {
            render_glossary_panel(ctx, &mut state, false, &palette);
        });
        let mut r_t2 = base_raw.clone();
        r_t2.events = vec![egui::Event::Text("TR".to_string())];
        let _ = ctx.run(r_t2, |ctx| {
            render_glossary_panel(ctx, &mut state, false, &palette);
        });
        assert_eq!(state.query, "MTR");

        // 2. Clicking near the left/top padding of the visual input frame must still focus TextEdit
        let ctx2 = egui::Context::default();
        crate::theme::apply_egui_theme(&ctx2, crate::theme::ThemeMode::Dark);
        let mut state2 = GlossaryState {
            open: true,
            focus_search: false,
            ..Default::default()
        };
        let _ = ctx2.run(base_raw.clone(), |ctx| {
            egui::TopBottomPanel::top("top_bar")
                .exact_height(42.0)
                .show(ctx, |_ui| {});
            render_glossary_panel(ctx, &mut state2, false, &palette);
        });
        let edge_pos = Pos2::new(1096.0, 91.0);
        let mut rd = base_raw.clone();
        rd.events = vec![
            egui::Event::PointerMoved(edge_pos),
            egui::Event::PointerButton {
                pos: edge_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = ctx2.run(rd, |ctx| {
            egui::TopBottomPanel::top("top_bar")
                .exact_height(42.0)
                .show(ctx, |_ui| {});
            render_glossary_panel(ctx, &mut state2, false, &palette);
        });
        let mut ru = base_raw.clone();
        ru.events = vec![
            egui::Event::PointerMoved(edge_pos),
            egui::Event::PointerButton {
                pos: edge_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = ctx2.run(ru, |ctx| {
            egui::TopBottomPanel::top("top_bar")
                .exact_height(42.0)
                .show(ctx, |_ui| {});
            render_glossary_panel(ctx, &mut state2, false, &palette);
        });
        assert!(
            ctx2.wants_keyboard_input(),
            "clicking edge padding inside input frame should focus TextEdit"
        );
        let mut r_ime1 = base_raw.clone();
        r_ime1.events = vec![
            egui::Event::Ime(egui::ImeEvent::Enabled),
            egui::Event::Ime(egui::ImeEvent::Preedit("xie".to_string())),
        ];
        let _ = ctx2.run(r_ime1, |ctx| {
            egui::TopBottomPanel::top("top_bar")
                .exact_height(42.0)
                .show(ctx, |_ui| {});
            render_glossary_panel(ctx, &mut state2, false, &palette);
        });
        let mut r_ime2 = base_raw.clone();
        r_ime2.events = vec![
            egui::Event::Ime(egui::ImeEvent::Commit("楔形".to_string())),
            egui::Event::Ime(egui::ImeEvent::Disabled),
        ];
        let _ = ctx2.run(r_ime2, |ctx| {
            egui::TopBottomPanel::top("top_bar")
                .exact_height(42.0)
                .show(ctx, |_ui| {});
            render_glossary_panel(ctx, &mut state2, false, &palette);
        });
        assert_eq!(state2.query, "楔形");

        // 3. Modal mode (portrait / narrow window): focus must survive Frame-1 sizing pass!
        let ctx_m = egui::Context::default();
        crate::theme::apply_egui_theme(&ctx_m, crate::theme::ThemeMode::Dark);
        let mut st_m = GlossaryState {
            open: true,
            focus_search: true,
            ..Default::default()
        };
        let raw_m = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 800.0))),
            focused: true,
            ..Default::default()
        };
        let _ = ctx_m.run(raw_m.clone(), |ctx| {
            render_glossary_panel(ctx, &mut st_m, true, &palette);
        });
        let _ = ctx_m.run(raw_m.clone(), |ctx| {
            render_glossary_panel(ctx, &mut st_m, true, &palette);
        });
        assert!(
            ctx_m.wants_keyboard_input(),
            "Modal search should focus after Window sizing pass"
        );
        let mut raw_mt = raw_m;
        raw_mt.events = vec![egui::Event::Text("20GB".to_string())];
        let _ = ctx_m.run(raw_mt, |ctx| {
            render_glossary_panel(ctx, &mut st_m, true, &palette);
        });
        assert_eq!(st_m.query, "20GB");
    }
}
