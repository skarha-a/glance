package it.glance.app.ui.theme

import androidx.compose.ui.graphics.Color

private fun c(hex: Long) = Color(0xFF000000 or hex)

private fun pal(
    bg: Long, fg: Long, muted: Long, accent: Long,
    red: Long, orange: Long, yellow: Long, green: Long, cyan: Long, blue: Long, purple: Long,
) = ThemePalette(c(bg), c(fg), c(muted), c(accent), c(red), c(orange), c(yellow), c(green), c(cyan), c(blue), c(purple))

private fun dark(id: String, name: String, source: String, p: ThemePalette) = ThemeDef(id, name, true, p, source)
private fun light(id: String, name: String, source: String, p: ThemePalette) = ThemeDef(id, name, false, p, source)

/** Catalogo dei temi. Fonti e licenze in docs/THEMES.md. */
object Themes {
    val macroFalcoLight = light(
        "macrofalco-light", "MacroFalco Chiaro", "MacroFalco",
        pal(0xF7F7F8, 0x1B1C1F, 0x5F6368, 0x2F6FDE, 0xD93838, 0xE8710A, 0xC98A00, 0x2E9E5B, 0x1A9AAE, 0x2F6FDE, 0x8B5CF6),
    )
    val macroFalcoDark = dark(
        "macrofalco-dark", "MacroFalco Scuro", "MacroFalco",
        pal(0x121315, 0xECEDEF, 0x9AA0A6, 0x60A5FA, 0xFF6B6B, 0xFF9F43, 0xFFD24D, 0x4ADE80, 0x22D3EE, 0x60A5FA, 0xC084FC),
    )

    val all: List<ThemeDef> = listOf(
        macroFalcoLight,
        macroFalcoDark,
        dark(
            "darkly", "Darkly", "KDE color scheme Darkly.colors (Bali10050/Darkly)",
            pal(0x222222, 0xF1F1F1, 0xC7C7C7, 0x1B91D5, 0xDA4453, 0xF67400, 0xC9CE3B, 0x24AD59, 0x3DAEE9, 0x3478DA, 0x73739E),
        ),
        dark(
            "dracula", "Dracula", "draculatheme.com",
            pal(0x282A36, 0xF8F8F2, 0x6272A4, 0xBD93F9, 0xFF5555, 0xFFB86C, 0xF1FA8C, 0x50FA7B, 0x8BE9FD, 0x8BE9FD, 0xFF79C6),
        ),
        light(
            "alucard", "Alucard", "draculatheme.com (Alucard)",
            pal(0xFFFBEB, 0x1F1F1F, 0x6C664B, 0x644AC9, 0xCB3A2A, 0xA34D14, 0x846E15, 0x14710A, 0x036A96, 0x036A96, 0xA3144D),
        ),
        dark(
            "monokai", "Monokai", "Monokai (Wimer Hazenberg)",
            pal(0x272822, 0xF8F8F2, 0x75715E, 0xA6E22E, 0xF92672, 0xFD971F, 0xE6DB74, 0xA6E22E, 0x66D9EF, 0x66D9EF, 0xAE81FF),
        ),
        dark(
            "monokai-pro", "Monokai Pro", "monokai.pro",
            pal(0x2D2A2E, 0xFCFCFA, 0x939293, 0xFFD866, 0xFF6188, 0xFC9867, 0xFFD866, 0xA9DC76, 0x78DCE8, 0x78DCE8, 0xAB9DF2),
        ),
        dark(
            "one-dark", "One Dark", "Atom One Dark",
            pal(0x282C34, 0xABB2BF, 0x7F848E, 0x61AFEF, 0xE06C75, 0xD19A66, 0xE5C07B, 0x98C379, 0x56B6C2, 0x61AFEF, 0xC678DD),
        ),
        light(
            "one-light", "One Light", "Atom One Light",
            pal(0xFAFAFA, 0x383A42, 0x696C77, 0x4078F2, 0xE45649, 0x986801, 0xC18401, 0x50A14F, 0x0184BC, 0x4078F2, 0xA626A4),
        ),
        dark(
            "solarized-dark", "Solarized Dark", "ethanschoonover.com/solarized",
            pal(0x002B36, 0x839496, 0x586E75, 0x268BD2, 0xDC322F, 0xCB4B16, 0xB58900, 0x859900, 0x2AA198, 0x268BD2, 0x6C71C4),
        ),
        light(
            "solarized-light", "Solarized Light", "ethanschoonover.com/solarized",
            pal(0xFDF6E3, 0x586E75, 0x657B83, 0x268BD2, 0xDC322F, 0xCB4B16, 0xB58900, 0x859900, 0x2AA198, 0x268BD2, 0x6C71C4),
        ),
        dark(
            "gruvbox-dark", "Gruvbox Dark", "github.com/morhetz/gruvbox",
            pal(0x282828, 0xEBDBB2, 0x928374, 0xFE8019, 0xFB4934, 0xFE8019, 0xFABD2F, 0xB8BB26, 0x8EC07C, 0x83A598, 0xD3869B),
        ),
        light(
            "gruvbox-light", "Gruvbox Light", "github.com/morhetz/gruvbox",
            pal(0xFBF1C7, 0x3C3836, 0x7C6F64, 0xAF3A03, 0x9D0006, 0xAF3A03, 0xB57614, 0x79740E, 0x427B58, 0x076678, 0x8F3F71),
        ),
        dark(
            "nord", "Nord", "nordtheme.com",
            pal(0x2E3440, 0xECEFF4, 0xD8DEE9, 0x88C0D0, 0xBF616A, 0xD08770, 0xEBCB8B, 0xA3BE8C, 0x88C0D0, 0x81A1C1, 0xB48EAD),
        ),
        dark(
            "tokyo-night", "Tokyo Night", "github.com/enkia/tokyo-night-vscode-theme",
            pal(0x1A1B26, 0xC0CAF5, 0x565F89, 0x7AA2F7, 0xF7768E, 0xFF9E64, 0xE0AF68, 0x9ECE6A, 0x7DCFFF, 0x7AA2F7, 0xBB9AF7),
        ),
        dark(
            "tokyo-night-storm", "Tokyo Night Storm", "github.com/enkia/tokyo-night-vscode-theme",
            pal(0x24283B, 0xC0CAF5, 0x737AA2, 0x7AA2F7, 0xF7768E, 0xFF9E64, 0xE0AF68, 0x9ECE6A, 0x7DCFFF, 0x7AA2F7, 0xBB9AF7),
        ),
        light(
            "tokyo-night-day", "Tokyo Night Day", "github.com/folke/tokyonight.nvim",
            pal(0xE1E2E7, 0x3760BF, 0x848CB5, 0x2E7DE9, 0xF52A65, 0xB15C00, 0x8C6C3E, 0x587539, 0x007197, 0x2E7DE9, 0x9854F1),
        ),
        light(
            "catppuccin-latte", "Catppuccin Latte", "catppuccin.com",
            pal(0xEFF1F5, 0x4C4F69, 0x6C6F85, 0x8839EF, 0xD20F39, 0xFE640B, 0xDF8E1D, 0x40A02B, 0x04A5E5, 0x1E66F5, 0x8839EF),
        ),
        dark(
            "catppuccin-frappe", "Catppuccin Frappé", "catppuccin.com",
            pal(0x303446, 0xC6D0F5, 0xA5ADCE, 0xCA9EE6, 0xE78284, 0xEF9F76, 0xE5C890, 0xA6D189, 0x99D1DB, 0x8CAAEE, 0xCA9EE6),
        ),
        dark(
            "catppuccin-macchiato", "Catppuccin Macchiato", "catppuccin.com",
            pal(0x24273A, 0xCAD3F5, 0xA5ADCB, 0xC6A0F6, 0xED8796, 0xF5A97F, 0xEED49F, 0xA6DA95, 0x91D7E3, 0x8AADF4, 0xC6A0F6),
        ),
        dark(
            "catppuccin-mocha", "Catppuccin Mocha", "catppuccin.com",
            pal(0x1E1E2E, 0xCDD6F4, 0xA6ADC8, 0xCBA6F7, 0xF38BA8, 0xFAB387, 0xF9E2AF, 0xA6E3A1, 0x89DCEB, 0x89B4FA, 0xCBA6F7),
        ),
        dark(
            "github-dark", "GitHub Dark", "github.com/primer/github-vscode-theme",
            pal(0x0D1117, 0xE6EDF3, 0x8B949E, 0x58A6FF, 0xFF7B72, 0xFFA657, 0xD29922, 0x3FB950, 0x56D4DD, 0x58A6FF, 0xBC8CFF),
        ),
        light(
            "github-light", "GitHub Light", "github.com/primer/github-vscode-theme",
            pal(0xFFFFFF, 0x1F2328, 0x656D76, 0x0969DA, 0xCF222E, 0xBC4C00, 0x9A6700, 0x1A7F37, 0x1B7C83, 0x0969DA, 0x8250DF),
        ),
        dark(
            "material-darker", "Material Darker", "material-theme.com",
            pal(0x212121, 0xEEFFFF, 0x7E7E7E, 0xFF9800, 0xF07178, 0xF78C6C, 0xFFCB6B, 0xC3E88D, 0x89DDFF, 0x82AAFF, 0xC792EA),
        ),
        dark(
            "material-palenight", "Material Palenight", "material-theme.com",
            pal(0x292D3E, 0xA6ACCD, 0x676E95, 0xC792EA, 0xF07178, 0xF78C6C, 0xFFCB6B, 0xC3E88D, 0x89DDFF, 0x82AAFF, 0xC792EA),
        ),
        dark(
            "ayu-dark", "Ayu Dark", "github.com/ayu-theme/ayu-colors",
            pal(0x0B0E14, 0xBFBDB6, 0x636A72, 0xE6B450, 0xF07178, 0xFF8F40, 0xE6B450, 0xAAD94C, 0x95E6CB, 0x59C2FF, 0xD2A6FF),
        ),
        dark(
            "ayu-mirage", "Ayu Mirage", "github.com/ayu-theme/ayu-colors",
            pal(0x1F2430, 0xCCCAC2, 0x707A8C, 0xFFCC66, 0xF28779, 0xFFAD66, 0xFFCC66, 0xD5FF80, 0x95E6CB, 0x73D0FF, 0xDFBFFF),
        ),
        light(
            "ayu-light", "Ayu Light", "github.com/ayu-theme/ayu-colors",
            pal(0xFCFCFC, 0x5C6166, 0x8A9199, 0xFFAA33, 0xF07171, 0xFA8D3E, 0xF2AE49, 0x86B300, 0x4CBF99, 0x399EE6, 0xA37ACC),
        ),
        dark(
            "night-owl", "Night Owl", "github.com/sdras/night-owl-vscode-theme",
            pal(0x011627, 0xD6DEEB, 0x637777, 0x7E57C2, 0xEF5350, 0xF78C6C, 0xFFCB8B, 0xADDB67, 0x7FDBCA, 0x82AAFF, 0xC792EA),
        ),
        light(
            "light-owl", "Light Owl", "github.com/sdras/night-owl-vscode-theme",
            pal(0xFBFBFB, 0x403F53, 0x989FB1, 0x2AA298, 0xDE3D3B, 0xC96765, 0xE0AF02, 0x08916A, 0x2AA298, 0x288ED7, 0x994CC3),
        ),
        dark(
            "cobalt2", "Cobalt2", "github.com/wesbos/cobalt2-vscode",
            pal(0x193549, 0xFFFFFF, 0x0088FF, 0xFFC600, 0xFF628C, 0xFF9D00, 0xFFC600, 0x3AD900, 0x80FCFF, 0x0088FF, 0xFB94FF),
        ),
        dark(
            "everforest-dark", "Everforest Dark", "github.com/sainnhe/everforest",
            pal(0x2D353B, 0xD3C6AA, 0x859289, 0xA7C080, 0xE67E80, 0xE69875, 0xDBBC7F, 0xA7C080, 0x83C092, 0x7FBBB3, 0xD699B6),
        ),
        light(
            "everforest-light", "Everforest Light", "github.com/sainnhe/everforest",
            pal(0xFDF6E3, 0x5C6A72, 0x939F91, 0x3A94C5, 0xF85552, 0xF57D26, 0xDFA000, 0x8DA101, 0x35A77C, 0x3A94C5, 0xDF69BA),
        ),
        dark(
            "rose-pine", "Rosé Pine", "rosepinetheme.com",
            pal(0x191724, 0xE0DEF4, 0x908CAA, 0xEBBCBA, 0xEB6F92, 0xEBBCBA, 0xF6C177, 0x31748F, 0x9CCFD8, 0x9CCFD8, 0xC4A7E7),
        ),
        dark(
            "rose-pine-moon", "Rosé Pine Moon", "rosepinetheme.com",
            pal(0x232136, 0xE0DEF4, 0x908CAA, 0xEA9A97, 0xEB6F92, 0xEA9A97, 0xF6C177, 0x3E8FB0, 0x9CCFD8, 0x9CCFD8, 0xC4A7E7),
        ),
        light(
            "rose-pine-dawn", "Rosé Pine Dawn", "rosepinetheme.com",
            pal(0xFAF4ED, 0x575279, 0x797593, 0x286983, 0xB4637A, 0xD7827E, 0xEA9D34, 0x286983, 0x56949F, 0x56949F, 0x907AA9),
        ),
        dark(
            "kanagawa", "Kanagawa", "github.com/rebelot/kanagawa.nvim",
            pal(0x1F1F28, 0xDCD7BA, 0x727169, 0x7E9CD8, 0xE46876, 0xFFA066, 0xE6C384, 0x98BB6C, 0x7AA89F, 0x7E9CD8, 0x957FB8),
        ),
        dark(
            "tomorrow-night", "Tomorrow Night", "github.com/chriskempson/tomorrow-theme",
            pal(0x1D1F21, 0xC5C8C6, 0x969896, 0x81A2BE, 0xCC6666, 0xDE935F, 0xF0C674, 0xB5BD68, 0x8ABEB7, 0x81A2BE, 0xB294BB),
        ),
        dark(
            "synthwave-84", "Synthwave '84", "github.com/robb0wen/synthwave-vscode",
            pal(0x262335, 0xF0EFF1, 0x848BBD, 0xFF7EDB, 0xFE4450, 0xF97E72, 0xFEDE5D, 0x72F1B8, 0x36F9F6, 0x2EE2FA, 0xFF7EDB),
        ),
        dark(
            "shades-of-purple", "Shades of Purple", "github.com/ahmadawais/shades-of-purple-vscode",
            pal(0x2D2B55, 0xFFFFFF, 0xA599E9, 0xFAD000, 0xEC3A37, 0xFF9D00, 0xFAD000, 0xA5FF90, 0x9EFFFF, 0x80AAFF, 0xFB94FF),
        ),
        dark(
            "zenburn", "Zenburn", "Zenburn (Jani Nurminen)",
            pal(0x3F3F3F, 0xDCDCCC, 0x9F9F8F, 0x8CD0D3, 0xCC9393, 0xDFAF8F, 0xF0DFAF, 0x7F9F7F, 0x93E0E3, 0x8CD0D3, 0xDC8CC3),
        ),
    )

    fun byId(id: String): ThemeDef? = all.firstOrNull { it.id == id }
}
