//! Approximates LaTeX with Unicode characters. Not real math typesetting.

const SYMBOLS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"),
    ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"), ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"),
    ("nu", "ν"), ("xi", "ξ"), ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"), ("upsilon", "υ"),
    ("phi", "φ"), ("varphi", "φ"), ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Delta", "Δ"),
    ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"), ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"),
    ("Omega", "Ω"), ("sum", "∑"), ("prod", "∏"), ("int", "∫"), ("oint", "∮"), ("partial", "∂"), ("nabla", "∇"),
    ("infty", "∞"), ("times", "×"), ("cdot", "·"), ("div", "÷"), ("pm", "±"), ("mp", "∓"), ("leq", "≤"),
    ("le", "≤"), ("geq", "≥"), ("ge", "≥"), ("neq", "≠"), ("ne", "≠"), ("approx", "≈"), ("equiv", "≡"),
    ("sim", "∼"), ("propto", "∝"), ("in", "∈"), ("notin", "∉"), ("subset", "⊂"), ("subseteq", "⊆"),
    ("supset", "⊃"), ("cup", "∪"), ("cap", "∩"), ("emptyset", "∅"), ("forall", "∀"), ("exists", "∃"),
    ("neg", "¬"), ("land", "∧"), ("lor", "∨"), ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"),
    ("Rightarrow", "⇒"), ("Leftarrow", "⇐"), ("Leftrightarrow", "⇔"), ("implies", "⇒"), ("iff", "⇔"),
    ("mapsto", "↦"), ("ldots", "…"), ("dots", "…"), ("cdots", "⋯"), ("quad", "  "), ("qquad", "    "),
    ("langle", "⟨"), ("rangle", "⟩"), ("circ", "∘"), ("star", "⋆"), ("prime", "′"), ("hbar", "ℏ"), ("ell", "ℓ"),
];

fn script(s: &str, sup: bool) -> String {
    let (from, to) = if sup {
        ("0123456789+-=()abcdefghijklmnoprstuvwxyz", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻ")
    } else {
        ("0123456789+-=()aehijklmnoprstuvx", "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ")
    };
    let t: Option<String> =
        s.chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect();
    let mark = if sup { '^' } else { '_' };
    t.unwrap_or_else(|| if s.chars().count() == 1 { format!("{mark}{s}") } else { format!("{mark}({s})") })
}

struct P<'a> {
    c: std::iter::Peekable<std::str::Chars<'a>>,
    depth: usize,
}

impl P<'_> {
    fn arg(&mut self) -> String {
        while self.c.next_if(|c| c.is_whitespace()).is_some() {}
        match self.c.next() {
            Some('{') => self.run(true),
            Some('\\') => self.command(),
            Some(c) => c.to_string(),
            None => String::new(),
        }
    }

    fn command(&mut self) -> String {
        let mut name = String::new();
        while let Some(c) = self.c.next_if(|c| c.is_ascii_alphabetic()) {
            name.push(c);
        }
        if name.is_empty() {
            return match self.c.next() {
                Some('\\') => "\n".into(),
                Some(',' | ';' | ':' | ' ') => " ".into(),
                Some('!') | None => String::new(),
                Some(c) => c.to_string(),
            };
        }
        let wrap = |s: String| if s.chars().count() > 1 { format!("({s})") } else { s };
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" => {
                let (a, b) = (self.arg(), self.arg());
                format!("{}/{}", wrap(a), wrap(b))
            }
            "sqrt" => format!("√{}", wrap(self.arg())),
            "text" | "mathrm" | "mathbf" | "mathit" | "operatorname" | "mathcal" => self.arg(),
            "vec" => format!("{}\u{20d7}", self.arg()),
            "hat" => format!("{}\u{302}", self.arg()),
            "bar" | "overline" => format!("{}\u{304}", self.arg()),
            "mathbb" => {
                let a = self.arg();
                match a.as_str() {
                    "R" => "ℝ".into(),
                    "N" => "ℕ".into(),
                    "Z" => "ℤ".into(),
                    "Q" => "ℚ".into(),
                    "C" => "ℂ".into(),
                    _ => a,
                }
            }
            "begin" | "end" => {
                self.arg();
                String::new()
            }
            "left" | "right" | "displaystyle" | "limits" => String::new(),
            n => SYMBOLS.iter().find(|(k, _)| *k == n).map_or(n.to_string(), |x| x.1.to_string()),
        }
    }

    fn run(&mut self, nested: bool) -> String {
        self.depth += 1;
        let mut out = String::new();
        // Bounded so pathological input cannot exhaust the stack.
        while self.depth < 64 {
            match self.c.next() {
                None => break,
                Some('}') if nested => break,
                Some('{') => out += &self.run(true),
                Some('\\') => out += &self.command(),
                Some('^') => {
                    let a = self.arg();
                    out += &script(&a, true);
                }
                Some('_') => {
                    let a = self.arg();
                    out += &script(&a, false);
                }
                Some('&') => out.push(' '),
                Some(c) => out.push(c),
            }
        }
        self.depth -= 1;
        out
    }
}

pub fn unicode(s: &str) -> String {
    P { c: s.trim().chars().peekable(), depth: 0 }.run(false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn formulas() {
        let u = super::unicode;
        assert_eq!(u(r"E = mc^2"), "E = mc²");
        assert_eq!(u(r"\frac{a+b}{2} \leq \sqrt{x_1}"), "(a+b)/2 ≤ √(x₁)");
        assert_eq!(u(r"\sum_{i=1}^{n} \alpha_i"), "∑ᵢ₌₁ⁿ αᵢ");
        u(&"{".repeat(100_000));
        u(&r"\sqrt".repeat(300));
    }
}
