#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalcMode {
    Standard,
    Scientific,
    Programmer,
}

impl CalcMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Scientific => "Scientific",
            Self::Programmer => "Programmer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngleUnit {
    Deg,
    Rad,
}

impl AngleUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Deg => "DEG",
            Self::Rad => "RAD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgBase {
    Hex,
    Dec,
    Oct,
    Bin,
}

impl ProgBase {
    pub fn radix(self) -> u32 {
        match self {
            Self::Hex => 16,
            Self::Dec => 10,
            Self::Oct => 8,
            Self::Bin => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Dec => "DEC",
            Self::Oct => "OCT",
            Self::Bin => "BIN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordWidth {
    Qword,
    Dword,
    Word,
    Byte,
}

impl WordWidth {
    pub fn bits(self) -> u32 {
        match self {
            Self::Qword => 64,
            Self::Dword => 32,
            Self::Word => 16,
            Self::Byte => 8,
        }
    }

    pub fn mask(self) -> u64 {
        match self {
            Self::Qword => u64::MAX,
            Self::Dword => 0x0000_0000_FFFF_FFFF,
            Self::Word => 0x0000_0000_0000_FFFF,
            Self::Byte => 0x0000_0000_0000_00FF,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Qword => "QWORD",
            Self::Dword => "DWORD",
            Self::Word => "WORD",
            Self::Byte => "BYTE",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Qword => Self::Dword,
            Self::Dword => Self::Word,
            Self::Word => Self::Byte,
            Self::Byte => Self::Qword,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Pow => "^",
            Self::Mod => "MOD",
            Self::BitAnd => "AND",
            Self::BitOr => "OR",
            Self::BitXor => "XOR",
            Self::Shl => "<<",
            Self::Shr => ">>",
        }
    }

    fn float_precedence(self) -> u8 {
        match self {
            Self::Add | Self::Sub => 1,
            Self::Mul | Self::Div => 2,
            Self::Pow => 3,
            _ => 0,
        }
    }

    fn float_right_assoc(self) -> bool {
        matches!(self, Self::Pow)
    }

    fn prog_precedence(self) -> u8 {
        match self {
            Self::BitOr => 0,
            Self::BitXor => 1,
            Self::BitAnd => 2,
            Self::Shl | Self::Shr => 3,
            Self::Add | Self::Sub => 4,
            Self::Mul | Self::Div | Self::Mod => 5,
            Self::Pow => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Sqrt,
    Reciprocal,
    Percent,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Square,
    Cube,
    Pow10,
    Exp,
    Ln,
    Log10,
    Factorial,
    BitNot,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprToken {
    Number(f64),
    Op(BinaryOp),
    LParen,
    RParen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgToken {
    Number(u64),
    Op(BinaryOp),
    LParen,
    RParen,
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub expression: String,
    pub result: String,
    pub float_value: Option<f64>,
    pub int_value: Option<u64>,
}

pub fn format_float(val: f64) -> String {
    if !val.is_finite() {
        return "Error".to_string();
    }
    let clean = if val.abs() < 1e-15 { 0.0 } else { val };
    if clean == 0.0 {
        return "0".to_string();
    }
    let abs = clean.abs();
    if (1e-9..1e14).contains(&abs) {
        let mut s = format!("{clean:.12}");
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        if s == "-0" {
            "0".to_string()
        } else {
            s
        }
    } else {
        let s = format!("{clean:.10e}");
        if let Some((mantissa, exp)) = s.split_once('e') {
            let mut m = mantissa.to_string();
            if m.contains('.') {
                while m.ends_with('0') {
                    m.pop();
                }
                if m.ends_with('.') {
                    m.pop();
                }
            }
            format!("{m}e{exp}")
        } else {
            s
        }
    }
}

pub fn to_signed_width(raw: u64, width: WordWidth) -> i64 {
    let masked = raw & width.mask();
    match width {
        WordWidth::Qword => masked as i64,
        WordWidth::Dword => (masked as u32) as i32 as i64,
        WordWidth::Word => (masked as u16) as i16 as i64,
        WordWidth::Byte => (masked as u8) as i8 as i64,
    }
}

pub fn format_prog_value(raw: u64, base: ProgBase, width: WordWidth) -> String {
    let masked = raw & width.mask();
    match base {
        ProgBase::Hex => format!("{masked:X}"),
        ProgBase::Dec => to_signed_width(masked, width).to_string(),
        ProgBase::Oct => format!("{masked:o}"),
        ProgBase::Bin => format!("{masked:b}"),
    }
}

pub fn format_prog_bin_grouped(raw: u64, width: WordWidth) -> String {
    let masked = raw & width.mask();
    let bin = format!("{masked:b}");
    let pad_len = ((bin.len() + 3) / 4) * 4;
    let padded = format!("{bin:0>pad_len$}");
    let mut out = String::with_capacity(padded.len() + padded.len() / 4);
    for (i, ch) in padded.chars().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

pub fn parse_prog_entry(s: &str, base: ProgBase, width: WordWidth) -> Result<u64, String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let raw = match base {
        ProgBase::Dec => {
            if let Ok(signed) = trimmed.parse::<i64>() {
                signed as u64
            } else {
                u64::from_str_radix(trimmed, 10)
                    .map_err(|_| "Invalid decimal number".to_string())?
            }
        }
        ProgBase::Hex | ProgBase::Oct | ProgBase::Bin => u64::from_str_radix(trimmed, base.radix())
            .map_err(|_| format!("Invalid {} number", base.label()))?,
    };
    Ok(raw & width.mask())
}

pub fn evaluate_float_tokens(tokens: &[ExprToken]) -> Result<f64, String> {
    if tokens.is_empty() {
        return Ok(0.0);
    }

    let mut output: Vec<ExprToken> = Vec::with_capacity(tokens.len());
    let mut ops: Vec<ExprToken> = Vec::new();

    for tok in tokens {
        match tok {
            ExprToken::Number(n) => output.push(ExprToken::Number(*n)),
            ExprToken::LParen => ops.push(ExprToken::LParen),
            ExprToken::RParen => {
                let mut found_open = false;
                while let Some(top) = ops.pop() {
                    if matches!(top, ExprToken::LParen) {
                        found_open = true;
                        break;
                    }
                    output.push(top);
                }
                if !found_open {
                    return Err("Mismatched parentheses".to_string());
                }
            }
            ExprToken::Op(op) => {
                while let Some(ExprToken::Op(top_op)) = ops.last() {
                    let should_pop = if op.float_right_assoc() {
                        top_op.float_precedence() > op.float_precedence()
                    } else {
                        top_op.float_precedence() >= op.float_precedence()
                    };
                    if should_pop {
                        output.push(ops.pop().unwrap());
                    } else {
                        break;
                    }
                }
                ops.push(ExprToken::Op(*op));
            }
        }
    }

    while let Some(top) = ops.pop() {
        if matches!(top, ExprToken::LParen | ExprToken::RParen) {
            return Err("Mismatched parentheses".to_string());
        }
        output.push(top);
    }

    let mut stack: Vec<f64> = Vec::new();
    for tok in output {
        match tok {
            ExprToken::Number(n) => stack.push(n),
            ExprToken::Op(op) => {
                let b = stack.pop().ok_or_else(|| "Invalid expression".to_string())?;
                let a = stack.pop().ok_or_else(|| "Invalid expression".to_string())?;
                let res = match op {
                    BinaryOp::Add => a + b,
                    BinaryOp::Sub => a - b,
                    BinaryOp::Mul => a * b,
                    BinaryOp::Div => {
                        if b == 0.0 {
                            return Err("Cannot divide by zero".to_string());
                        }
                        a / b
                    }
                    BinaryOp::Pow => a.powf(b),
                    _ => return Err("Unsupported operator".to_string()),
                };
                if !res.is_finite() {
                    return Err("Result is undefined".to_string());
                }
                stack.push(res);
            }
            _ => return Err("Invalid expression".to_string()),
        }
    }

    if stack.len() != 1 {
        return Err("Invalid expression".to_string());
    }
    Ok(stack[0])
}

pub fn evaluate_prog_tokens(tokens: &[ProgToken], width: WordWidth) -> Result<u64, String> {
    if tokens.is_empty() {
        return Ok(0);
    }

    let mut output: Vec<ProgToken> = Vec::with_capacity(tokens.len());
    let mut ops: Vec<ProgToken> = Vec::new();

    for tok in tokens {
        match tok {
            ProgToken::Number(n) => output.push(ProgToken::Number(*n & width.mask())),
            ProgToken::LParen => ops.push(ProgToken::LParen),
            ProgToken::RParen => {
                let mut found_open = false;
                while let Some(top) = ops.pop() {
                    if matches!(top, ProgToken::LParen) {
                        found_open = true;
                        break;
                    }
                    output.push(top);
                }
                if !found_open {
                    return Err("Mismatched parentheses".to_string());
                }
            }
            ProgToken::Op(op) => {
                while let Some(ProgToken::Op(top_op)) = ops.last() {
                    if top_op.prog_precedence() >= op.prog_precedence() {
                        output.push(ops.pop().unwrap());
                    } else {
                        break;
                    }
                }
                ops.push(ProgToken::Op(*op));
            }
        }
    }

    while let Some(top) = ops.pop() {
        if matches!(top, ProgToken::LParen | ProgToken::RParen) {
            return Err("Mismatched parentheses".to_string());
        }
        output.push(top);
    }

    let mask = width.mask();
    let bits = width.bits();
    let mut stack: Vec<u64> = Vec::new();
    for tok in output {
        match tok {
            ProgToken::Number(n) => stack.push(n & mask),
            ProgToken::Op(op) => {
                let b = stack.pop().ok_or_else(|| "Invalid expression".to_string())?;
                let a = stack.pop().ok_or_else(|| "Invalid expression".to_string())?;
                let res = match op {
                    BinaryOp::Add => a.wrapping_add(b) & mask,
                    BinaryOp::Sub => a.wrapping_sub(b) & mask,
                    BinaryOp::Mul => {
                        let sa = to_signed_width(a, width);
                        let sb = to_signed_width(b, width);
                        (sa.wrapping_mul(sb) as u64) & mask
                    }
                    BinaryOp::Div => {
                        let sb = to_signed_width(b, width);
                        if sb == 0 {
                            return Err("Cannot divide by zero".to_string());
                        }
                        let sa = to_signed_width(a, width);
                        (sa.wrapping_div(sb) as u64) & mask
                    }
                    BinaryOp::Mod => {
                        let sb = to_signed_width(b, width);
                        if sb == 0 {
                            return Err("Cannot divide by zero".to_string());
                        }
                        let sa = to_signed_width(a, width);
                        (sa.wrapping_rem(sb) as u64) & mask
                    }
                    BinaryOp::BitAnd => (a & b) & mask,
                    BinaryOp::BitOr => (a | b) & mask,
                    BinaryOp::BitXor => (a ^ b) & mask,
                    BinaryOp::Shl => {
                        if b >= bits as u64 {
                            0
                        } else {
                            ((a & mask) << (b as u32)) & mask
                        }
                    }
                    BinaryOp::Shr => {
                        if b >= bits as u64 {
                            0
                        } else {
                            (a & mask) >> (b as u32)
                        }
                    }
                    BinaryOp::Pow => return Err("Unsupported operator".to_string()),
                };
                stack.push(res);
            }
            _ => return Err("Invalid expression".to_string()),
        }
    }

    if stack.len() != 1 {
        return Err("Invalid expression".to_string());
    }
    Ok(stack[0] & mask)
}

pub fn eval_unary_float(op: UnaryOp, val: f64, angle: AngleUnit) -> Result<f64, String> {
    let to_rad = |v: f64| match angle {
        AngleUnit::Deg => v.to_radians(),
        AngleUnit::Rad => v,
    };
    let from_rad = |v: f64| match angle {
        AngleUnit::Deg => v.to_degrees(),
        AngleUnit::Rad => v,
    };

    let res = match op {
        UnaryOp::Negate => -val,
        UnaryOp::Sqrt => {
            if val < 0.0 {
                return Err("Invalid input".to_string());
            }
            val.sqrt()
        }
        UnaryOp::Reciprocal => {
            if val == 0.0 {
                return Err("Cannot divide by zero".to_string());
            }
            1.0 / val
        }
        UnaryOp::Percent => val / 100.0,
        UnaryOp::Sin => {
            let r = to_rad(val).sin();
            if r.abs() < 1e-15 { 0.0 } else { r }
        }
        UnaryOp::Cos => {
            let r = to_rad(val).cos();
            if r.abs() < 1e-15 { 0.0 } else { r }
        }
        UnaryOp::Tan => {
            let rad = to_rad(val);
            if rad.cos().abs() < 1e-12 {
                return Err("Invalid input".to_string());
            }
            let r = rad.tan();
            if r.abs() < 1e-15 { 0.0 } else { r }
        }
        UnaryOp::Asin => {
            if !(-1.0..=1.0).contains(&val) {
                return Err("Invalid input".to_string());
            }
            from_rad(val.asin())
        }
        UnaryOp::Acos => {
            if !(-1.0..=1.0).contains(&val) {
                return Err("Invalid input".to_string());
            }
            from_rad(val.acos())
        }
        UnaryOp::Atan => from_rad(val.atan()),
        UnaryOp::Square => val * val,
        UnaryOp::Cube => val * val * val,
        UnaryOp::Pow10 => 10.0_f64.powf(val),
        UnaryOp::Exp => val.exp(),
        UnaryOp::Ln => {
            if val <= 0.0 {
                return Err("Invalid input".to_string());
            }
            val.ln()
        }
        UnaryOp::Log10 => {
            if val <= 0.0 {
                return Err("Invalid input".to_string());
            }
            val.log10()
        }
        UnaryOp::Factorial => {
            if val < 0.0 || val.fract().abs() > 1e-12 || val > 170.0 {
                return Err("Invalid input".to_string());
            }
            let n = val.round() as u64;
            let mut acc = 1.0_f64;
            for k in 2..=n {
                acc *= k as f64;
            }
            acc
        }
        UnaryOp::BitNot => return Err("Bitwise NOT is Programmer-only".to_string()),
    };

    if !res.is_finite() {
        return Err("Result is undefined".to_string());
    }
    Ok(res)
}

#[derive(Debug, Clone)]
pub struct CalcEngine {
    pub mode: CalcMode,
    pub angle: AngleUnit,
    pub prog_base: ProgBase,
    pub word_width: WordWidth,
    pub entry: String,
    pub entering_new: bool,
    pub expression_preview: String,
    pub float_tokens: Vec<ExprToken>,
    pub prog_tokens: Vec<ProgToken>,
    pub last_float_repeat: Option<(BinaryOp, f64)>,
    pub last_prog_repeat: Option<(BinaryOp, u64)>,
    pub memory: f64,
    pub error: Option<String>,
    pub history: Vec<HistoryEntry>,
}

impl Default for CalcEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl CalcEngine {
    pub fn new() -> Self {
        Self {
            mode: CalcMode::Standard,
            angle: AngleUnit::Deg,
            prog_base: ProgBase::Dec,
            word_width: WordWidth::Qword,
            entry: "0".to_string(),
            entering_new: true,
            expression_preview: String::new(),
            float_tokens: Vec::new(),
            prog_tokens: Vec::new(),
            last_float_repeat: None,
            last_prog_repeat: None,
            memory: 0.0,
            error: None,
            history: Vec::new(),
        }
    }

    pub fn has_memory(&self) -> bool {
        self.memory != 0.0
    }

    pub fn set_mode(&mut self, mode: CalcMode) {
        if self.mode == mode {
            return;
        }
        let switching_prog =
            (self.mode == CalcMode::Programmer) != (mode == CalcMode::Programmer);
        self.mode = mode;
        if switching_prog {
            self.clear_all();
        }
    }

    pub fn set_prog_base(&mut self, new_base: ProgBase) {
        if self.prog_base == new_base {
            return;
        }
        let val = self.current_prog_value().unwrap_or(0);
        self.prog_base = new_base;
        self.entry = format_prog_value(val, new_base, self.word_width);
    }

    pub fn set_word_width(&mut self, width: WordWidth) {
        if self.word_width == width {
            return;
        }
        let val = self.current_prog_value().unwrap_or(0) & width.mask();
        self.word_width = width;
        self.entry = format_prog_value(val, self.prog_base, width);
    }

    pub fn clear_all(&mut self) {
        self.entry = "0".to_string();
        self.entering_new = true;
        self.expression_preview.clear();
        self.float_tokens.clear();
        self.prog_tokens.clear();
        self.last_float_repeat = None;
        self.last_prog_repeat = None;
        self.error = None;
    }

    pub fn clear_entry(&mut self) {
        self.entry = "0".to_string();
        self.entering_new = true;
        self.error = None;
    }

    pub fn backspace(&mut self) {
        if self.error.is_some() {
            self.clear_entry();
            return;
        }
        if self.entering_new {
            return;
        }
        self.entry.pop();
        if self.entry.is_empty() || self.entry == "-" {
            self.entry = "0".to_string();
            self.entering_new = true;
        }
    }

    pub fn current_float_value(&self) -> Result<f64, String> {
        if let Some(err) = &self.error {
            return Err(err.clone());
        }
        self.entry
            .parse::<f64>()
            .map_err(|_| "Invalid number".to_string())
    }

    pub fn current_prog_value(&self) -> Result<u64, String> {
        if let Some(err) = &self.error {
            return Err(err.clone());
        }
        parse_prog_entry(&self.entry, self.prog_base, self.word_width)
    }

    pub fn input_digit(&mut self, ch: char) {
        let up = ch.to_ascii_uppercase();
        if self.mode == CalcMode::Programmer {
            let valid = match self.prog_base {
                ProgBase::Bin => matches!(up, '0' | '1'),
                ProgBase::Oct => ('0'..='7').contains(&up),
                ProgBase::Dec => up.is_ascii_digit(),
                ProgBase::Hex => up.is_ascii_hexdigit(),
            };
            if !valid {
                return;
            }
        } else if !up.is_ascii_digit() {
            return;
        }

        if self.error.is_some() {
            self.clear_all();
        }
        if self.entering_new {
            self.entry = up.to_string();
            self.entering_new = false;
            if self.float_tokens.is_empty() && self.prog_tokens.is_empty() {
                self.expression_preview.clear();
            }
        } else if self.entry == "0" {
            self.entry = up.to_string();
        } else if self.entry.len() < 64 {
            self.entry.push(up);
        }
    }

    pub fn input_decimal(&mut self) {
        if self.mode == CalcMode::Programmer {
            return;
        }
        if self.error.is_some() {
            self.clear_all();
        }
        if self.entering_new {
            self.entry = "0.".to_string();
            self.entering_new = false;
            if self.float_tokens.is_empty() {
                self.expression_preview.clear();
            }
        } else if !self.entry.contains('.') {
            self.entry.push('.');
        }
    }

    pub fn input_constant(&mut self, val: f64) {
        if self.mode == CalcMode::Programmer {
            return;
        }
        if self.error.is_some() {
            self.clear_all();
        }
        self.entry = format_float(val);
        self.entering_new = false;
    }

    pub fn open_paren(&mut self) {
        if self.error.is_some() {
            self.clear_all();
        }
        if self.mode == CalcMode::Programmer {
            let can_open = self.prog_tokens.is_empty()
                || matches!(
                    self.prog_tokens.last(),
                    Some(ProgToken::Op(_)) | Some(ProgToken::LParen)
                );
            if can_open {
                self.prog_tokens.push(ProgToken::LParen);
                self.entering_new = true;
                self.entry = "0".to_string();
                self.refresh_preview();
            }
        } else {
            let can_open = self.float_tokens.is_empty()
                || matches!(
                    self.float_tokens.last(),
                    Some(ExprToken::Op(_)) | Some(ExprToken::LParen)
                );
            if can_open {
                self.float_tokens.push(ExprToken::LParen);
                self.entering_new = true;
                self.entry = "0".to_string();
                self.refresh_preview();
            }
        }
    }

    pub fn close_paren(&mut self) {
        if self.error.is_some() {
            return;
        }
        if self.mode == CalcMode::Programmer {
            let open_count = self
                .prog_tokens
                .iter()
                .filter(|t| matches!(t, ProgToken::LParen))
                .count();
            let close_count = self
                .prog_tokens
                .iter()
                .filter(|t| matches!(t, ProgToken::RParen))
                .count();
            if open_count <= close_count {
                return;
            }
            if !matches!(self.prog_tokens.last(), Some(ProgToken::RParen)) {
                match self.current_prog_value() {
                    Ok(v) => self.prog_tokens.push(ProgToken::Number(v)),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            self.prog_tokens.push(ProgToken::RParen);
            self.entering_new = true;
            self.refresh_preview();
        } else {
            let open_count = self
                .float_tokens
                .iter()
                .filter(|t| matches!(t, ExprToken::LParen))
                .count();
            let close_count = self
                .float_tokens
                .iter()
                .filter(|t| matches!(t, ExprToken::RParen))
                .count();
            if open_count <= close_count {
                return;
            }
            if !matches!(self.float_tokens.last(), Some(ExprToken::RParen)) {
                match self.current_float_value() {
                    Ok(v) => self.float_tokens.push(ExprToken::Number(v)),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            self.float_tokens.push(ExprToken::RParen);
            self.entering_new = true;
            self.refresh_preview();
        }
    }

    pub fn push_binary_op(&mut self, op: BinaryOp) {
        if self.error.is_some() {
            return;
        }
        self.last_float_repeat = None;
        self.last_prog_repeat = None;

        if self.mode == CalcMode::Programmer {
            if self.entering_new && matches!(self.prog_tokens.last(), Some(ProgToken::Op(_))) {
                self.prog_tokens.pop();
                self.prog_tokens.push(ProgToken::Op(op));
            } else {
                if !matches!(self.prog_tokens.last(), Some(ProgToken::RParen)) {
                    match self.current_prog_value() {
                        Ok(v) => self.prog_tokens.push(ProgToken::Number(v)),
                        Err(e) => {
                            self.error = Some(e);
                            return;
                        }
                    }
                }
                self.prog_tokens.push(ProgToken::Op(op));
                self.entering_new = true;
            }
        } else if self.entering_new && matches!(self.float_tokens.last(), Some(ExprToken::Op(_))) {
            self.float_tokens.pop();
            self.float_tokens.push(ExprToken::Op(op));
        } else {
            if !matches!(self.float_tokens.last(), Some(ExprToken::RParen)) {
                match self.current_float_value() {
                    Ok(v) => self.float_tokens.push(ExprToken::Number(v)),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            self.float_tokens.push(ExprToken::Op(op));
            self.entering_new = true;
        }
        self.refresh_preview();
    }

    pub fn apply_unary_op(&mut self, op: UnaryOp) {
        if self.error.is_some() {
            return;
        }
        if self.mode == CalcMode::Programmer {
            match op {
                UnaryOp::Negate => {
                    if let Ok(v) = self.current_prog_value() {
                        let neg = (-(to_signed_width(v, self.word_width)) as u64)
                            & self.word_width.mask();
                        self.entry = format_prog_value(neg, self.prog_base, self.word_width);
                    }
                }
                UnaryOp::BitNot => {
                    if let Ok(v) = self.current_prog_value() {
                        let inv = (!v) & self.word_width.mask();
                        self.entry = format_prog_value(inv, self.prog_base, self.word_width);
                        self.entering_new = true;
                    }
                }
                _ => {}
            }
            return;
        }

        if op == UnaryOp::Negate && !self.entering_new {
            if self.entry.starts_with('-') {
                self.entry.remove(0);
            } else if self.entry != "0" {
                self.entry.insert(0, '-');
            }
            return;
        }

        let val = match self.current_float_value() {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };

        if op == UnaryOp::Percent {
            // Classic Win98 Calc percent: for `lhs + rhs %` or `lhs - rhs %`, computes `lhs * (rhs / 100)`.
            if self.float_tokens.len() >= 2 {
                if let (Some(ExprToken::Number(lhs)), Some(ExprToken::Op(bop))) = (
                    self.float_tokens.get(self.float_tokens.len() - 2),
                    self.float_tokens.last(),
                ) {
                    if matches!(bop, BinaryOp::Add | BinaryOp::Sub) {
                        let pct = lhs * (val / 100.0);
                        self.entry = format_float(pct);
                        self.entering_new = false;
                        return;
                    }
                }
            }
        }

        match eval_unary_float(op, val, self.angle) {
            Ok(res) => {
                self.entry = format_float(res);
                self.entering_new = true;
            }
            Err(e) => {
                self.error = Some(e);
            }
        }
    }

    pub fn evaluate(&mut self) {
        if self.error.is_some() {
            return;
        }

        if self.mode == CalcMode::Programmer {
            if self.prog_tokens.is_empty() {
                if let Some((op, rhs)) = self.last_prog_repeat {
                    if let Ok(lhs) = self.current_prog_value() {
                        let expr = vec![
                            ProgToken::Number(lhs),
                            ProgToken::Op(op),
                            ProgToken::Number(rhs),
                        ];
                        self.finish_prog_eval(expr);
                        return;
                    }
                }
                return;
            }

            let mut tokens = std::mem::take(&mut self.prog_tokens);
            if matches!(tokens.last(), Some(ProgToken::Op(_)) | Some(ProgToken::LParen)) {
                match self.current_prog_value() {
                    Ok(v) => tokens.push(ProgToken::Number(v)),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            } else if !matches!(tokens.last(), Some(ProgToken::RParen)) {
                match self.current_prog_value() {
                    Ok(v) => tokens.push(ProgToken::Number(v)),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            // Auto-close unmatched left parens
            let open_c = tokens
                .iter()
                .filter(|t| matches!(t, ProgToken::LParen))
                .count();
            let close_c = tokens
                .iter()
                .filter(|t| matches!(t, ProgToken::RParen))
                .count();
            for _ in close_c..open_c {
                tokens.push(ProgToken::RParen);
            }
            if tokens.len() >= 3 {
                if let (Some(ProgToken::Op(op)), Some(ProgToken::Number(rhs))) = (
                    tokens.get(tokens.len() - 2).copied(),
                    tokens.last().copied(),
                ) {
                    self.last_prog_repeat = Some((op, rhs));
                }
            }
            self.finish_prog_eval(tokens);
            return;
        }

        if self.float_tokens.is_empty() {
            if let Some((op, rhs)) = self.last_float_repeat {
                if let Ok(lhs) = self.current_float_value() {
                    let expr = vec![
                        ExprToken::Number(lhs),
                        ExprToken::Op(op),
                        ExprToken::Number(rhs),
                    ];
                    self.finish_float_eval(expr);
                    return;
                }
            }
            return;
        }

        let mut tokens = std::mem::take(&mut self.float_tokens);
        if !matches!(tokens.last(), Some(ExprToken::RParen)) {
            match self.current_float_value() {
                Ok(v) => tokens.push(ExprToken::Number(v)),
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            }
        }
        let open_c = tokens
            .iter()
            .filter(|t| matches!(t, ExprToken::LParen))
            .count();
        let close_c = tokens
            .iter()
            .filter(|t| matches!(t, ExprToken::RParen))
            .count();
        for _ in close_c..open_c {
            tokens.push(ExprToken::RParen);
        }

        if tokens.len() >= 3 {
            if let (Some(ExprToken::Op(op)), Some(ExprToken::Number(rhs))) = (
                tokens.get(tokens.len() - 2).cloned(),
                tokens.last().cloned(),
            ) {
                self.last_float_repeat = Some((op, rhs));
            }
        }
        self.finish_float_eval(tokens);
    }

    fn finish_float_eval(&mut self, tokens: Vec<ExprToken>) {
        let preview = Self::format_float_tokens(&tokens);
        match evaluate_float_tokens(&tokens) {
            Ok(val) => {
                let res_str = format_float(val);
                self.expression_preview = format!("{preview} =");
                self.entry = res_str.clone();
                self.entering_new = true;
                self.history.insert(
                    0,
                    HistoryEntry {
                        expression: preview,
                        result: res_str,
                        float_value: Some(val),
                        int_value: None,
                    },
                );
                self.history.truncate(50);
            }
            Err(e) => {
                self.expression_preview = preview;
                self.error = Some(e);
            }
        }
    }

    fn finish_prog_eval(&mut self, tokens: Vec<ProgToken>) {
        let preview = self.format_prog_tokens(&tokens);
        match evaluate_prog_tokens(&tokens, self.word_width) {
            Ok(val) => {
                let res_str = format_prog_value(val, self.prog_base, self.word_width);
                self.expression_preview = format!("{preview} =");
                self.entry = res_str.clone();
                self.entering_new = true;
                self.history.insert(
                    0,
                    HistoryEntry {
                        expression: preview,
                        result: res_str,
                        float_value: None,
                        int_value: Some(val),
                    },
                );
                self.history.truncate(50);
            }
            Err(e) => {
                self.expression_preview = preview;
                self.error = Some(e);
            }
        }
    }

    pub fn memory_clear(&mut self) {
        self.memory = 0.0;
    }

    pub fn memory_recall(&mut self) {
        self.error = None;
        if self.mode == CalcMode::Programmer {
            let val = (self.memory as i64 as u64) & self.word_width.mask();
            self.entry = format_prog_value(val, self.prog_base, self.word_width);
        } else {
            self.entry = format_float(self.memory);
        }
        self.entering_new = true;
    }

    pub fn memory_store(&mut self) {
        if self.mode == CalcMode::Programmer {
            if let Ok(v) = self.current_prog_value() {
                self.memory = to_signed_width(v, self.word_width) as f64;
                self.entering_new = true;
            }
        } else if let Ok(v) = self.current_float_value() {
            self.memory = v;
            self.entering_new = true;
        }
    }

    pub fn memory_add(&mut self) {
        if self.mode == CalcMode::Programmer {
            if let Ok(v) = self.current_prog_value() {
                self.memory += to_signed_width(v, self.word_width) as f64;
                self.entering_new = true;
            }
        } else if let Ok(v) = self.current_float_value() {
            self.memory += v;
            self.entering_new = true;
        }
    }

    pub fn memory_sub(&mut self) {
        if self.mode == CalcMode::Programmer {
            if let Ok(v) = self.current_prog_value() {
                self.memory -= to_signed_width(v, self.word_width) as f64;
                self.entering_new = true;
            }
        } else if let Ok(v) = self.current_float_value() {
            self.memory -= v;
            self.entering_new = true;
        }
    }

    pub fn load_history_entry(&mut self, idx: usize) {
        let Some(item) = self.history.get(idx).cloned() else {
            return;
        };
        self.error = None;
        if self.mode == CalcMode::Programmer {
            if let Some(iv) = item.int_value {
                self.entry = format_prog_value(iv, self.prog_base, self.word_width);
            } else if let Some(fv) = item.float_value {
                let iv = (fv as i64 as u64) & self.word_width.mask();
                self.entry = format_prog_value(iv, self.prog_base, self.word_width);
            }
        } else if let Some(fv) = item.float_value {
            self.entry = format_float(fv);
        } else if let Some(iv) = item.int_value {
            self.entry = format_float(iv as i64 as f64);
        }
        self.entering_new = true;
    }

    pub fn display_text(&self) -> &str {
        self.error.as_deref().unwrap_or(&self.entry)
    }

    fn format_float_tokens(tokens: &[ExprToken]) -> String {
        let mut out = String::new();
        for tok in tokens {
            match tok {
                ExprToken::Number(n) => out.push_str(&format_float(*n)),
                ExprToken::Op(op) => {
                    out.push(' ');
                    out.push_str(op.symbol());
                    out.push(' ');
                }
                ExprToken::LParen => out.push('('),
                ExprToken::RParen => out.push(')'),
            }
        }
        out
    }

    fn format_prog_tokens(&self, tokens: &[ProgToken]) -> String {
        let mut out = String::new();
        for tok in tokens {
            match tok {
                ProgToken::Number(n) => {
                    out.push_str(&format_prog_value(*n, self.prog_base, self.word_width));
                }
                ProgToken::Op(op) => {
                    out.push(' ');
                    out.push_str(op.symbol());
                    out.push(' ');
                }
                ProgToken::LParen => out.push('('),
                ProgToken::RParen => out.push(')'),
            }
        }
        out
    }

    fn refresh_preview(&mut self) {
        if self.mode == CalcMode::Programmer {
            self.expression_preview = self.format_prog_tokens(&self.prog_tokens);
        } else {
            self.expression_preview = Self::format_float_tokens(&self.float_tokens);
        }
    }
}
