<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  type Entry = { date: string; preview: string; full: string };

  const PAGE_SIZE = 8;

  let scope = $state<"sprint" | "all">("sprint");
  let allEntries = $state<Entry[]>([]);
  let page = $state(0);
  let isLoading = $state(true);
  let statusMessage = $state("");
  let statusIsError = $state(false);

  // Editor state
  let editingDate = $state<string | null>(null);
  let editorContent = $state("");
  let editorDate = $state(today());
  let isSaving = $state(false);

  function today() {
    return new Date().toISOString().split("T")[0];
  }

  function preview(content: string) {
    const first = content.split("\n")[0].trim();
    return first.length > 80 ? first.slice(0, 80) + "…" : first || "(empty)";
  }

  $effect(() => {
    // Re-fetch when scope changes
    scope;
    loadEntries();
  });

  async function loadEntries() {
    isLoading = true;
    try {
      const raw: [string, string][] = await invoke("journal_list", {
        scope: scope === "all" ? "all" : "",
      });
      // Sort newest first
      allEntries = raw
        .sort((a, b) => b[0].localeCompare(a[0]))
        .map(([date, full]) => ({ date, full, preview: preview(full) }));
      page = 0;
    } catch (error) {
      showError(`${error}`);
    } finally {
      isLoading = false;
    }
  }

  async function openEntry(entry: Entry) {
    editingDate = entry.date;
    editorDate = entry.date;
    editorContent = entry.full;
  }

  function openNew() {
    editingDate = "__new__";
    editorDate = today();
    editorContent = "";
  }

  function closeEditor() {
    editingDate = null;
    editorContent = "";
  }

  async function saveEntry() {
    if (!editorDate) return;
    isSaving = true;
    try {
      await invoke("journal_save", { date: editorDate, content: editorContent });
      showSuccess("Entry saved.");
      closeEditor();
      await loadEntries();
    } catch (error) {
      showError(`${error}`);
    } finally {
      isSaving = false;
    }
  }

  function showSuccess(msg: string) { statusMessage = msg; statusIsError = false; }
  function showError(msg: string)   { statusMessage = msg; statusIsError = true; }

  let totalPages = $derived(Math.max(1, Math.ceil(allEntries.length / PAGE_SIZE)));
  let pageEntries = $derived(allEntries.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE));

  onMount(loadEntries);
</script>

<div class="journal-container">
  {#if editingDate !== null}
    <!-- Editor view -->
    <div class="header">
      <button class="btn-ghost back-btn" onclick={closeEditor}>← Back</button>
      <h2>{editingDate === "__new__" ? "New Entry" : "Edit Entry"}</h2>
    </div>

    <div class="editor-card card">
      <div class="form-group">
        <label for="entry-date">Date</label>
        <input id="entry-date" type="date" bind:value={editorDate} disabled={isSaving} />
      </div>
      <div class="form-group">
        <label for="entry-content">Notes</label>
        <textarea
          id="entry-content"
          bind:value={editorContent}
          placeholder="What did you work on today?"
          rows={16}
          disabled={isSaving}
        ></textarea>
      </div>
      <div class="form-actions">
        <button class="btn-primary" onclick={saveEntry} disabled={isSaving || !editorDate}>
          {isSaving ? "Saving..." : "Save"}
        </button>
        <button class="btn-ghost" onclick={closeEditor} disabled={isSaving}>Cancel</button>
      </div>
    </div>

  {:else}
    <!-- List view -->
    <div class="header">
      <h2>Journal</h2>
      <div class="scope-toggle">
        <button
          class="toggle-btn {scope === 'sprint' ? 'active' : ''}"
          onclick={() => { scope = "sprint"; }}
        >Current Sprint</button>
        <button
          class="toggle-btn {scope === 'all' ? 'active' : ''}"
          onclick={() => { scope = "all"; }}
        >All</button>
      </div>
      <button class="btn-primary new-btn" onclick={openNew}>+ New Entry</button>
    </div>

    {#if isLoading}
      <p class="muted">Loading...</p>
    {:else if allEntries.length === 0}
      <p class="muted">
        {scope === "sprint" ? "No entries in the current sprint yet." : "No journal entries yet."}
      </p>
    {:else}
      <div class="entry-list">
        {#each pageEntries as entry (entry.date)}
          <button class="entry-card" onclick={() => openEntry(entry)}>
            <span class="entry-date">{entry.date}</span>
            <span class="entry-preview">{entry.preview}</span>
          </button>
        {/each}
      </div>

      {#if totalPages > 1}
        <div class="pagination">
          <button class="btn-ghost pag-btn" onclick={() => { page -= 1; }} disabled={page === 0}>←</button>
          <span class="pag-label">Page {page + 1} of {totalPages}</span>
          <button class="btn-ghost pag-btn" onclick={() => { page += 1; }} disabled={page >= totalPages - 1}>→</button>
        </div>
      {/if}
    {/if}
  {/if}

  {#if statusMessage}
    <div class="status-message {statusIsError ? 'error' : 'success'}">
      {statusMessage}
      <button class="dismiss" onclick={() => { statusMessage = ""; }}>×</button>
    </div>
  {/if}
</div>

<style>
  .journal-container {
    padding: 20px 30px;
    max-width: 800px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .header {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  h2 {
    color: #ffffff;
    margin: 0;
    font-weight: 500;
    font-size: 1.5rem;
    flex: 1;
  }

  .muted {
    color: #888888;
    font-size: 0.9rem;
    margin: 0;
  }

  /* Scope toggle */
  .scope-toggle {
    display: flex;
    border: 1px solid #444444;
    border-radius: 4px;
    overflow: hidden;
  }

  .toggle-btn {
    background-color: transparent;
    color: #888888;
    border: none;
    padding: 5px 12px;
    font-size: 0.8rem;
    font-family: inherit;
    cursor: pointer;
    transition: background-color 0.15s, color 0.15s;
  }

  .toggle-btn:not(:last-child) {
    border-right: 1px solid #444444;
  }

  .toggle-btn:hover:not(.active) {
    background-color: #2a2d2e;
    color: #cccccc;
  }

  .toggle-btn.active {
    background-color: #007acc;
    color: #ffffff;
  }

  .new-btn {
    flex-shrink: 0;
  }

  /* Entry list */
  .entry-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .entry-card {
    display: flex;
    align-items: baseline;
    gap: 16px;
    background-color: #252526;
    border: 1px solid #333333;
    border-radius: 6px;
    padding: 12px 16px;
    cursor: pointer;
    text-align: left;
    width: 100%;
    font-family: inherit;
    transition: background-color 0.15s, border-color 0.15s;
  }

  .entry-card:hover {
    background-color: #2a2d2e;
    border-color: #444444;
  }

  .entry-date {
    color: #cccccc;
    font-size: 0.875rem;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .entry-preview {
    color: #888888;
    font-size: 0.875rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Pagination */
  .pagination {
    display: flex;
    align-items: center;
    gap: 12px;
    justify-content: center;
  }

  .pag-btn {
    padding: 5px 12px;
  }

  .pag-label {
    color: #888888;
    font-size: 0.85rem;
  }

  /* Editor */
  .editor-card {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .card {
    background-color: #252526;
    border: 1px solid #333333;
    border-radius: 6px;
    padding: 16px;
  }

  .back-btn {
    flex-shrink: 0;
    font-size: 0.875rem;
  }

  .form-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .form-actions {
    display: flex;
    gap: 8px;
  }

  label {
    font-size: 0.85rem;
    color: #cccccc;
    font-weight: 500;
  }

  input[type="date"], textarea {
    background-color: #3c3c3c;
    color: #cccccc;
    border: 1px solid #444444;
    border-radius: 4px;
    padding: 7px 10px;
    font-size: 0.9rem;
    font-family: inherit;
    outline: none;
    color-scheme: dark;
  }

  textarea {
    resize: vertical;
  }

  input[type="date"]:focus, textarea:focus {
    border-color: #007acc;
  }

  input[type="date"]:disabled, textarea:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }

  /* Buttons */
  button {
    font-family: inherit;
    font-size: 0.875rem;
    border-radius: 4px;
    border: none;
    cursor: pointer;
    padding: 7px 14px;
    font-weight: 500;
    transition: background-color 0.15s;
  }

  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .btn-primary {
    background-color: #007acc;
    color: #ffffff;
  }
  .btn-primary:hover:not(:disabled) { background-color: #0098ff; }

  .btn-ghost {
    background-color: transparent;
    color: #888888;
    border: 1px solid #444444;
  }
  .btn-ghost:hover:not(:disabled) { color: #cccccc; border-color: #666666; }

  /* Status message */
  .status-message {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 14px;
    border-radius: 4px;
    font-size: 0.875rem;
    line-height: 1.4;
  }

  .status-message.success { background-color: #1e3a1e; color: #89d185; }
  .status-message.error   { background-color: #3a1a1a; color: #f48771; }

  .dismiss {
    background: none;
    border: none;
    cursor: pointer;
    color: inherit;
    padding: 0;
    font-size: 1.1rem;
    line-height: 1;
    opacity: 0.7;
    flex-shrink: 0;
  }
  .dismiss:hover { opacity: 1; }
</style>
