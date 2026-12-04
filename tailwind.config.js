/* global require, module */
const plugin = require("tailwindcss/plugin");
const palette = require("./src/lib/themePalette.json");

function variables(colors) {
  const semantic = {
    ...colors,
    "card-foreground": colors.foreground,
    ring: colors.primary,
    "sidebar-foreground": colors.foreground,
    "sidebar-primary": colors.primary,
    "sidebar-primary-foreground": colors["primary-foreground"],
    "sidebar-border": colors.border,
    "sidebar-ring": colors.primary,
  };
  return Object.fromEntries(Object.entries(semantic).map(([name, value]) => [`--${name}`, value]));
}

/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ["./index.html", "./src/**/*.{js,jsx,ts,tsx}"],
  plugins: [plugin(({ addBase }) => {
    addBase({ ":root": variables(palette.light), ".dark": variables(palette.dark) });
  })],
};
