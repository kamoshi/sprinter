<script lang="ts">
  let { activeTab = $bindable() } = $props<{ activeTab: string }>();

  const tabs = ["Goals", "Journal", "Chat", "Config"];
</script>

<nav class="sidebar">
  {#each tabs as tab}
    <button
      class="tab {activeTab === tab ? 'active' : ''}"
      onclick={() => (activeTab = tab)}
    >
      {tab}
    </button>
  {/each}
</nav>

<style>
  .sidebar {
    width: 200px; /* VSCode-like side panel width */
    background-color: #252526;
    border-right: 1px solid #333333;
    display: flex;
    flex-direction: column;
  }

  .tab {
    background: transparent;
    border: none;
    color: #cccccc;
    text-align: left;
    padding: 8px 20px;
    font-size: 13px;
    cursor: pointer;
    transition:
      background-color 0.2s,
      color 0.2s;
    font-family: inherit;
    outline: none;
  }

  .tab:hover {
    color: #ffffff;
    background-color: #2a2d2e;
  }

  .tab.active {
    color: #ffffff;
    background-color: #37373d;
    border-left: 2px solid #007acc; /* VSCode blue accent */
    padding-left: 18px; /* Offset for the border */
  }
</style>
