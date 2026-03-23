<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  let models: string[] = $state([]);
  let currentModel = $state("");
  let statusMessage = $state("");
  let isLoading = $state(true);
  let isSaving = $state(false);

  async function loadConfig() {
    isLoading = true;
    try {
      // Fetch available models from Ollama
      models = await invoke("get_models");
      
      // Fetch the currently selected model from the database
      // The config_get command returns a tuple: (model, strictness)
      const config: [string, string] = await invoke("config_get");
      currentModel = config[0];
    } catch (error) {
      console.error("Failed to load config or models:", error);
      statusMessage = `Error: ${error}`;
    } finally {
      isLoading = false;
    }
  }

  async function saveModel() {
    isSaving = true;
    statusMessage = "";
    try {
      await invoke("config_set_model", { model: currentModel });
      statusMessage = "Model saved successfully!";
      setTimeout(() => { statusMessage = ""; }, 3000);
    } catch (error) {
      console.error("Failed to save model:", error);
      statusMessage = `Error saving model: ${error}`;
    } finally {
      isSaving = false;
    }
  }

  onMount(() => {
    loadConfig();
  });
</script>

<div class="config-container">
  <h2>Configuration</h2>
  <p class="description">Configure the AI model used by Sprinter.</p>

  <div class="settings-card">
    <div class="setting-group">
      <label for="model-select">Ollama Model</label>
      
      {#if isLoading}
        <div class="loading">Loading models...</div>
      {:else if models.length === 0}
        <div class="error">No models found. Make sure Ollama is running.</div>
      {:else}
        <div class="input-row">
          <select id="model-select" bind:value={currentModel} disabled={isSaving}>
            {#each models as model}
              <option value={model}>{model}</option>
            {/each}
          </select>
          <button class="save-btn" onclick={saveModel} disabled={isSaving || !currentModel}>
            {isSaving ? 'Saving...' : 'Save'}
          </button>
        </div>
      {/if}
    </div>

    {#if statusMessage}
      <div class="status-message {statusMessage.startsWith('Error') ? 'error' : 'success'}">
        {statusMessage}
      </div>
    {/if}
  </div>
</div>

<style>
  .config-container {
    padding: 20px 30px;
    max-width: 800px;
  }
  
  h2 {
    color: #ffffff;
    margin-top: 0;
    font-weight: 500;
    font-size: 1.5rem;
    margin-bottom: 5px;
  }

  .description {
    color: #999999;
    margin-bottom: 25px;
    font-size: 0.95rem;
  }

  .settings-card {
    background-color: #252526;
    border: 1px solid #333333;
    border-radius: 6px;
    padding: 20px;
  }

  .setting-group {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  label {
    font-size: 0.9rem;
    font-weight: 500;
    color: #cccccc;
  }

  .input-row {
    display: flex;
    gap: 10px;
  }

  select {
    flex: 1;
    background-color: #3c3c3c;
    color: #cccccc;
    border: 1px solid #444444;
    padding: 8px 12px;
    border-radius: 4px;
    font-size: 0.9rem;
    outline: none;
    cursor: pointer;
    color-scheme: dark;
  }

  select:focus {
    border-color: #007acc;
  }

  select:disabled {
    opacity: 0.7;
    cursor: not-allowed;
  }

  .save-btn {
    background-color: #007acc;
    color: white;
    border: none;
    padding: 8px 16px;
    border-radius: 4px;
    cursor: pointer;
    font-weight: 500;
    font-family: inherit;
    font-size: 0.875rem;
    transition: background-color 0.15s;
  }

  .save-btn:hover:not(:disabled) {
    background-color: #0098ff;
  }

  .save-btn:disabled {
    background-color: #007acc80;
    cursor: not-allowed;
  }

  .loading, .error, .success {
    font-size: 0.9rem;
    padding: 10px;
    border-radius: 4px;
  }

  .loading {
    color: #888888;
  }

  .status-message {
    margin-top: 15px;
    font-size: 0.9rem;
  }

  .error {
    color: #f48771;
  }

  .success {
    color: #89d185;
  }
</style>