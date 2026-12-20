/**
 * Puts `text` on the clipboard. The async Clipboard API is tried first (it works in the Tauri
 * webview when the page has focus, which a button click guarantees); if it is missing or refuses,
 * a hidden textarea and `execCommand("copy")` do the job. Returns whether the text was copied.
 */
export async function copyText(text: string, doc: Document = document, nav: Navigator = navigator): Promise<boolean> {
  try {
    if (nav.clipboard?.writeText) {
      await nav.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Falls through to the textarea route.
  }
  const area = doc.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  doc.body.appendChild(area);
  try {
    area.select();
    return doc.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
  }
}
