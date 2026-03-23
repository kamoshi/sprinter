<script lang="ts">
  import { invoke, Channel } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  type Sprint = {
    id: number;
    status: string;
    created_at: string;
    ended_at: string | null;
  };

  type Goal = {
    id: number;
    sprint_id: number;
    description: string;
    stake: number;
    deadline: string;
    evidence: string | null;
    status: string;
    attempts: number;
  };

  type StatusResponse = {
    points: number;
    active_sprint: Sprint | null;
    pending_goals: Goal[];
  };

  let points = $state(0);
  let activeSprint = $state<Sprint | null>(null);
  let goals = $state<Goal[]>([]);
  let isLoading = $state(true);
  let statusMessage = $state("");
  let statusIsError = $state(false);

  // Add goal form
  let showAddForm = $state(false);
  let newDescription = $state("");
  let newDays = $state(7);
  let newStake = $state(10);
  let isAddingGoal = $state(false);

  // Submit evidence
  let submittingGoalId = $state<number | null>(null);
  let evidenceText = $state("");
  let isSubmitting = $state(false);

  // Sprint wrap
  let isWrapping = $state(false);
  let wrapReport = $state("");

  // Rendered HTML from LLM (justifications, report)
  let justificationHtml = $state("");

  async function loadStatus() {
    isLoading = true;
    try {
      const s: StatusResponse = await invoke("status");
      points = s.points;
      activeSprint = s.active_sprint;
      if (activeSprint) {
        goals = await invoke("goal_list", { scope: "" });
      } else {
        goals = [];
      }
    } catch (error) {
      showError(`Failed to load status: ${error}`);
    } finally {
      isLoading = false;
    }
  }

  async function startSprint() {
    try {
      await invoke("sprint_start");
      showSuccess("Sprint started!");
      await loadStatus();
    } catch (error) {
      showError(`${error}`);
    }
  }

  async function wrapSprint() {
    if (!confirm("Wrap up the current sprint? This will finalize all goals and generate a report.")) return;
    isWrapping = true;
    wrapReport = "";

    const onChunk = new Channel<string>();
    onChunk.onmessage = (chunk: string) => {
      wrapReport += chunk;
    };

    try {
      const result: { sprint_id: number; report: string } = await invoke("sprint_wrap", { onChunk });
      wrapReport = result.report; // swap raw streamed text for rendered HTML
      showSuccess("Sprint wrapped!");
      await loadStatus();
    } catch (error) {
      showError(`${error}`);
    } finally {
      isWrapping = false;
    }
  }

  async function addGoal() {
    if (!newDescription.trim()) return;
    isAddingGoal = true;
    try {
      const result: { goal_id: number; justification: string; stake: number; new_balance: number } =
        await invoke("goal_add", {
          description: newDescription.trim(),
          days: newDays,
          stake: newStake,
        });
      showSuccess(`Goal added (ID #${result.goal_id}). New balance: ${result.new_balance} pts.`);
      justificationHtml = result.justification;
      newDescription = "";
      newDays = 7;
      newStake = 10;
      showAddForm = false;
      await loadStatus();
    } catch (error) {
      showError(`${error}`);
    } finally {
      isAddingGoal = false;
    }
  }

  async function submitGoal(id: number) {
    if (!evidenceText.trim()) return;
    isSubmitting = true;
    try {
      const result: { verdict: string; justification: string; payout: number | null; new_balance: number; attempts: number; max_attempts: number } =
        await invoke("goal_submit", { id, evidence: evidenceText.trim() });

      const verdictLabel: Record<string, string> = {
        PASS: "Accepted",
        FAIL_REJECTED: "Rejected",
        FAIL_MAX_ATTEMPTS: "Failed (max attempts)",
        FAILED_DEADLINE: "Failed (deadline missed)",
      };

      const label = verdictLabel[result.verdict] ?? result.verdict;
      const payoutText = result.payout != null ? ` Payout: +${result.payout} pts.` : "";
      showSuccess(`${label}.${payoutText} Balance: ${result.new_balance} pts.`);
      justificationHtml = result.justification;
      submittingGoalId = null;
      evidenceText = "";
      await loadStatus();
    } catch (error) {
      showError(`${error}`);
    } finally {
      isSubmitting = false;
    }
  }

  async function giveUp(id: number) {
    if (!confirm("Give up on this goal? Your staked points will be lost.")) return;
    try {
      const stake: number = await invoke("goal_give_up", { id });
      showSuccess(`Gave up on goal. ${stake} pts staked were forfeited.`);
      await loadStatus();
    } catch (error) {
      showError(`${error}`);
    }
  }

  function showSuccess(msg: string) {
    statusMessage = msg;
    statusIsError = false;
  }

  function showError(msg: string) {
    statusMessage = msg;
    statusIsError = true;
  }

  function statusColor(status: string) {
    switch (status) {
      case "accepted": return "status-accepted";
      case "failed": return "status-failed";
      case "rejected": return "status-rejected";
      default: return "status-pending";
    }
  }

  onMount(loadStatus);
</script>

<div class="goals-container">
  <div class="header">
    <h2>Goals</h2>
    {#if !isLoading}
      <span class="points-badge">{points} pts</span>
    {/if}
  </div>

  {#if isLoading}
    <p class="muted">Loading...</p>
  {:else if !activeSprint}
    <div class="empty-state">
      <p class="muted">No active sprint. Start one to begin tracking goals.</p>
      <button class="btn-primary" onclick={startSprint}>Start Sprint</button>
    </div>
  {:else}
    <div class="sprint-bar">
      <span class="muted">Sprint #{activeSprint.id} — started {activeSprint.created_at.split("T")[0]}</span>
      <button class="btn-danger" onclick={wrapSprint} disabled={isWrapping}>
        {isWrapping ? "Wrapping..." : "Wrap Sprint"}
      </button>
    </div>

    <!-- Goals list -->
    {#if goals.length === 0}
      <p class="muted">No goals yet.</p>
    {:else}
      <div class="goal-list">
        {#each goals as goal (goal.id)}
          <div class="goal-card">
            <div class="goal-header">
              <span class="goal-desc">{goal.description}</span>
              <span class="badge {statusColor(goal.status)}">{goal.status}</span>
            </div>
            <div class="goal-meta">
              <span>Stake: {goal.stake} pts</span>
              <span>Deadline: {goal.deadline}</span>
              {#if goal.status === "pending"}
                <span>Attempts: {goal.attempts}/3</span>
              {/if}
            </div>

            {#if goal.status === "pending"}
              {#if submittingGoalId === goal.id}
                <div class="evidence-form">
                  <textarea
                    bind:value={evidenceText}
                    placeholder="Describe your evidence..."
                    rows={3}
                    disabled={isSubmitting}
                  ></textarea>
                  <div class="evidence-actions">
                    <button class="btn-primary" onclick={() => submitGoal(goal.id)} disabled={isSubmitting || !evidenceText.trim()}>
                      {isSubmitting ? "Submitting..." : "Submit"}
                    </button>
                    <button class="btn-ghost" onclick={() => { submittingGoalId = null; evidenceText = ""; }} disabled={isSubmitting}>
                      Cancel
                    </button>
                  </div>
                </div>
              {:else}
                <div class="goal-actions">
                  <button class="btn-secondary" onclick={() => { submittingGoalId = goal.id; evidenceText = ""; }}>
                    Submit Evidence
                  </button>
                  <button class="btn-ghost-danger" onclick={() => giveUp(goal.id)}>Give Up</button>
                </div>
              {/if}
            {/if}
          </div>
        {/each}
      </div>
    {/if}

    <!-- Add goal -->
    {#if showAddForm}
      <div class="add-form card">
        <h3>New Goal</h3>
        <div class="form-group">
          <label for="goal-desc">Description</label>
          <textarea
            id="goal-desc"
            bind:value={newDescription}
            placeholder="What do you commit to achieving?"
            rows={3}
            disabled={isAddingGoal}
          ></textarea>
        </div>
        <div class="form-row">
          <div class="form-group">
            <label for="goal-days">Days</label>
            <input id="goal-days" type="number" min={1} max={90} bind:value={newDays} disabled={isAddingGoal} />
          </div>
          <div class="form-group">
            <label for="goal-stake">Stake (pts)</label>
            <input id="goal-stake" type="number" min={1} max={points} bind:value={newStake} disabled={isAddingGoal} />
          </div>
        </div>
        <div class="form-actions">
          <button class="btn-primary" onclick={addGoal} disabled={isAddingGoal || !newDescription.trim()}>
            {isAddingGoal ? "Adding..." : "Add Goal"}
          </button>
          <button class="btn-ghost" onclick={() => { showAddForm = false; }} disabled={isAddingGoal}>Cancel</button>
        </div>
      </div>
    {:else}
      <button class="btn-secondary add-goal-btn" onclick={() => { showAddForm = true; }}>+ Add Goal</button>
    {/if}
  {/if}

  {#if statusMessage}
    <div class="status-message {statusIsError ? 'error' : 'success'}">
      {statusMessage}
      <button class="dismiss" onclick={() => { statusMessage = ""; }}>×</button>
    </div>
  {/if}

  {#if justificationHtml}
    <div class="card md">
      {@html justificationHtml}
    </div>
  {/if}

  {#if wrapReport}
    <div class="report card {isWrapping ? '' : 'md'}">
      <h3>Sprint Report</h3>
      {#if isWrapping}
        <pre class="streaming">{wrapReport}</pre>
      {:else}
        {@html wrapReport}
      {/if}
    </div>
  {/if}
</div>

<style>
  .goals-container {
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
    margin-bottom: 4px;
  }

  h2 {
    color: #ffffff;
    margin: 0;
    font-weight: 500;
    font-size: 1.5rem;
  }

  h3 {
    color: #cccccc;
    margin: 0 0 12px;
    font-weight: 500;
    font-size: 1rem;
  }

  .points-badge {
    background-color: #007acc;
    color: white;
    font-size: 0.8rem;
    font-weight: 600;
    padding: 2px 10px;
    border-radius: 12px;
  }

  .muted {
    color: #888888;
    font-size: 0.9rem;
    margin: 0;
  }

  .empty-state {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sprint-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    background-color: #252526;
    border: 1px solid #333333;
    border-radius: 6px;
    padding: 10px 14px;
  }

  .card {
    background-color: #252526;
    border: 1px solid #333333;
    border-radius: 6px;
    padding: 16px;
  }

  .goal-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .goal-card {
    background-color: #252526;
    border: 1px solid #333333;
    border-radius: 6px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .goal-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .goal-desc {
    color: #d4d4d4;
    font-size: 0.95rem;
    flex: 1;
  }

  .badge {
    font-size: 0.75rem;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 10px;
    white-space: nowrap;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .status-pending  { background-color: #3a3a00; color: #d4c447; }
  .status-accepted { background-color: #1a3a1a; color: #89d185; }
  .status-failed   { background-color: #3a1a1a; color: #f48771; }
  .status-rejected { background-color: #3a1a1a; color: #f48771; }

  .goal-meta {
    display: flex;
    gap: 16px;
    font-size: 0.8rem;
    color: #888888;
  }

  .goal-actions {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }

  .evidence-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 4px;
  }

  .evidence-actions {
    display: flex;
    gap: 8px;
  }

  .add-goal-btn {
    align-self: flex-start;
  }

  .add-form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .form-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .form-row {
    display: flex;
    gap: 12px;
  }

  .form-row .form-group {
    flex: 1;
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

  input, textarea {
    background-color: #3c3c3c;
    color: #cccccc;
    border: 1px solid #444444;
    border-radius: 4px;
    padding: 7px 10px;
    font-size: 0.9rem;
    font-family: inherit;
    outline: none;
    resize: vertical;
  }

  input:focus, textarea:focus {
    border-color: #007acc;
  }

  input:disabled, textarea:disabled {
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

  .btn-secondary {
    background-color: #3c3c3c;
    color: #cccccc;
    border: 1px solid #555555;
  }
  .btn-secondary:hover:not(:disabled) { background-color: #4a4a4a; }

  .btn-ghost {
    background-color: transparent;
    color: #888888;
    border: 1px solid #444444;
  }
  .btn-ghost:hover:not(:disabled) { color: #cccccc; border-color: #666666; }

  .btn-danger {
    background-color: #6e1a1a;
    color: #f48771;
    border: 1px solid #8b2020;
  }
  .btn-danger:hover:not(:disabled) { background-color: #8b2020; }

  .btn-ghost-danger {
    background-color: transparent;
    color: #f48771;
    border: 1px solid #6e1a1a;
  }
  .btn-ghost-danger:hover:not(:disabled) { background-color: #3a1a1a; }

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

  .streaming {
    color: #cccccc;
    font-size: 0.875rem;
    white-space: pre-wrap;
    margin: 0;
    line-height: 1.6;
    font-family: inherit;
  }

  .md :global(p) { margin: 0.4em 0; color: #cccccc; }
  .md :global(p:first-child) { margin-top: 0; }
  .md :global(p:last-child) { margin-bottom: 0; }
  .md :global(h1),
  .md :global(h2),
  .md :global(h3),
  .md :global(h4) {
    margin: 0.7em 0 0.3em;
    font-weight: 600;
    color: #ffffff;
    line-height: 1.3;
  }
  .md :global(h1) { font-size: 1.1rem; }
  .md :global(h2) { font-size: 1rem; }
  .md :global(h3),
  .md :global(h4) { font-size: 0.95rem; }
  .md :global(ul),
  .md :global(ol) {
    margin: 0.4em 0;
    padding-left: 1.4em;
    color: #cccccc;
  }
  .md :global(li) { margin: 0.2em 0; }
  .md :global(code) {
    background-color: #1e1e1e;
    border-radius: 3px;
    padding: 0.1em 0.35em;
    font-family: 'Fira Code', 'Cascadia Code', monospace;
    font-size: 0.875em;
    color: #ce9178;
  }
  .md :global(pre) {
    background-color: #1e1e1e;
    border: 1px solid #333333;
    border-radius: 4px;
    padding: 10px 12px;
    overflow-x: auto;
    margin: 0.5em 0;
  }
  .md :global(pre code) {
    background: none;
    padding: 0;
    color: #cccccc;
  }
  .md :global(blockquote) {
    border-left: 3px solid #444444;
    margin: 0.5em 0;
    padding: 0.2em 0.8em;
    color: #aaaaaa;
  }
  .md :global(a) { color: #4fc3f7; text-decoration: none; }
  .md :global(a:hover) { text-decoration: underline; }
  .md :global(hr) {
    border: none;
    border-top: 1px solid #333333;
    margin: 0.8em 0;
  }
  .md :global(strong) { color: #ffffff; font-weight: 600; }
  .md :global(table) {
    border-collapse: collapse;
    font-size: 0.875em;
    margin: 0.5em 0;
    width: 100%;
  }
  .md :global(th),
  .md :global(td) {
    border: 1px solid #444444;
    padding: 5px 10px;
    color: #cccccc;
  }
  .md :global(th) { background-color: #1e1e1e; color: #ffffff; }
</style>
