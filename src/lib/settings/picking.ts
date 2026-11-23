// Set while a Windows dialog opened from Settings (e.g. picking a widget .zip) has focus,
// so the settings window doesn't treat losing focus to it as "close" (Settings.svelte).
export const picking = { active: false };
