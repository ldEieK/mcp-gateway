export function ThemeScript() {
  const script = `
    (function() {
      try {
        var d = document.documentElement;
        var colors = {
          slate: { p: "215 25% 63%", rgb: "148, 162, 180", from: "#94a2b4", to: "#7a8a9e", lt: "#475569" },
          orange: { p: "25 70% 63%", rgb: "217, 152, 105", from: "#d99869", to: "#c78555", lt: "#c2591a" },
          indigo: { p: "239 50% 68%", rgb: "130, 134, 212", from: "#868ad4", to: "#6f73c4", lt: "#4f46e5" },
          purple: { p: "270 55% 68%", rgb: "181, 140, 240", from: "#b58cf0", to: "#966de0", lt: "#7c3aed" },
          emerald: { p: "160 55% 48%", rgb: "46, 168, 128", from: "#38bd91", to: "#249c74", lt: "#047857" },
          rose: { p: "342 76% 68%", rgb: "236, 111, 148", from: "#f27fa4", to: "#df5c85", lt: "#be185d" },
          amber: { p: "45 55% 63%", rgb: "198, 165, 95", from: "#d4ab58", to: "#ba9142", lt: "#b45309" },
          blue: { p: "212 76% 58%", rgb: "66, 138, 232", from: "#569bf2", to: "#3a7bd5", lt: "#1d4ed8" }
        };

        function hexRgb(hex) {
          var h = (hex || "").replace("#", "");
          if (h.length === 6) {
            return parseInt(h.slice(0,2),16) + ", " + parseInt(h.slice(2,4),16) + ", " + parseInt(h.slice(4,6),16);
          }
          return "148, 162, 180";
        }

        var savedMode = localStorage.getItem("theme-mode") || "dark";
        var savedPreset = localStorage.getItem("theme-preset") || "obsidian";
        d.dataset.themeMode = savedMode;
        d.dataset.themePreset = savedPreset;
        d.style.colorScheme = savedMode;

        var savedColor = localStorage.getItem("theme-color");
        var c = colors[savedColor] || colors.orange;
        d.style.setProperty("--theme-primary", c.p);
        d.style.setProperty("--theme-primary-rgb", c.rgb);
        d.style.setProperty("--theme-gradient-from", c.from);
        d.style.setProperty("--theme-gradient-to", c.to);
        d.style.setProperty("--theme-text-color", savedMode === "light" ? c.lt : c.from);

        var bgRaw = localStorage.getItem("theme-bg-config");
        if (bgRaw) {
          var bg = JSON.parse(bgRaw);
          if (bg && bg.baseFrom) {
            d.style.setProperty("--theme-bg-color", bg.baseFrom);
            if (bg.enabled === false) {
              d.style.setProperty("--theme-bg-image", "none");
            } else {
              var g1 = hexRgb(bg.glow1Color);
              var g2 = hexRgb(bg.glow2Color);
              var img =
                "radial-gradient(ellipse 75% 70% at 15% 18%, rgba(" + g1 + ", " + (bg.glow1Opacity || 0.14) + ") 0%, transparent 58%), " +
                "radial-gradient(ellipse 68% 65% at 85% 84%, rgba(" + g2 + ", " + (bg.glow2Opacity || 0.10) + ") 0%, transparent 58%), " +
                "linear-gradient(" + (bg.angle || 135) + "deg, " + bg.baseFrom + " 0%, " + (bg.baseTo || bg.baseFrom) + " 100%)";
              d.style.setProperty("--theme-bg-image", img);
            }
          }
        } else {
          var bgColor = localStorage.getItem("theme-bg-color");
          if (bgColor) d.style.setProperty("--theme-bg-color", bgColor);
        }

        if (savedMode === "light") {
          d.style.setProperty("--text-primary", "rgba(15, 23, 42, 0.96)");
          d.style.setProperty("--text-secondary", "rgba(30, 41, 59, 0.88)");
          d.style.setProperty("--text-tertiary", "rgba(51, 65, 85, 0.78)");
          d.style.setProperty("--text-muted", "rgba(71, 85, 105, 0.72)");
          d.style.setProperty("--surface-hover", "rgba(15, 23, 42, 0.06)");
          d.style.setProperty("--surface-hover-strong", "rgba(15, 23, 42, 0.11)");
          d.style.setProperty("--surface-border-hover", "rgba(15, 23, 42, 0.18)");
        } else {
          d.style.setProperty("--surface-hover", "rgba(255, 255, 255, 0.08)");
          d.style.setProperty("--surface-hover-strong", "rgba(255, 255, 255, 0.14)");
          d.style.setProperty("--surface-border-hover", "rgba(255, 255, 255, 0.22)");
        }

        var glass = localStorage.getItem("theme-glass");
        if (glass) {
          var g = JSON.parse(glass);
          d.style.setProperty("--glass-opacity", g.opacity);
          d.style.setProperty("--glass-blur", g.blur + "px");
          d.style.setProperty("--glass-border-opacity", g.borderOpacity);
          d.style.setProperty("--glass-saturation", g.saturation + "%");
        }
      } catch(e) {}
    })();
  `;

  return (
    <script
      dangerouslySetInnerHTML={{ __html: script }}
      suppressHydrationWarning
    />
  );
}
