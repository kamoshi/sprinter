<script lang="ts">
  import Sidebar from '$lib/components/Sidebar.svelte';
  import Goals from '$lib/components/Goals.svelte';
  import Chat from '$lib/components/Chat.svelte';
  import Config from '$lib/components/Config.svelte';
  import Journal from '$lib/components/Journal.svelte';

  let activeTab = $state('Goals');
</script>

<div class="app-container">
  <Sidebar bind:activeTab />
  <main class="content">
    {#if activeTab === 'Goals'}
      <Goals />
    {:else if activeTab === 'Chat'}
      <Chat />
    {:else if activeTab === 'Journal'}
      <Journal />
    {:else if activeTab === 'Config'}
      <Config />
    {/if}
  </main>
</div>

<style>
  :global(body) {
    margin: 0;
    padding: 0;
    font-family: Inter, Avenir, Helvetica, Arial, sans-serif;
    background-color: #1e1e1e;
    color: #cccccc;
    height: 100vh;
    overflow: hidden;
  }

  .app-container {
    display: flex;
    height: 100vh;
    width: 100vw;
  }

  .content {
    flex: 1;
    overflow-y: auto;
    background-color: #1e1e1e;
  }
</style>