// What just finished: a summary to read, and a note that stays until dismissed.
export const results = $state({ last: null, notes: [] });
let next = 0;
// `stay` keeps the current screen when the summary closes; otherwise it returns to Overview.
export function finished({ title, detail, failed = [], trash = false, stay = false, summary = true, bad = failed.length > 0 }) {
  const result = { id: ++next, title, detail, failed, trash, stay, bad };
  if (summary) results.last = result;
  results.notes.push(result);
}
export const dismiss = (id) => (results.notes = results.notes.filter((n) => n.id !== id));
