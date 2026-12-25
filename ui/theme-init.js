try {
  const savedTheme = localStorage.getItem("dtok_theme");
  if (savedTheme) document.documentElement.setAttribute("data-theme", savedTheme);
  const savedVars = localStorage.getItem("dtok_custom_theme_vars");
  if (savedVars) {
    const parsed = JSON.parse(savedVars);
    for (const [k, v] of Object.entries(parsed)) {
      document.documentElement.style.setProperty(k, v);
    }
  }
} catch (_) {}
