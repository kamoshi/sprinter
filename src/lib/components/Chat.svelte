<script lang="ts">
  import { invoke, Channel } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";

  type ChatMessage = {
    id: number;
    sprint_id: number;
    role: string;
    content: string;
    created_at: string;
  };

  let messages: { role: string; content: string }[] = $state([]);
  let draft = $state("");
  let isSending = $state(false);
  let chatContainer: HTMLElement;
  let statusMessage = $state("");

  async function loadHistory() {
    try {
      const history: ChatMessage[] = await invoke("chat_history");
      messages = history.map((msg) => ({
        role: msg.role,
        content: msg.content,
      }));
      scrollToBottom();
    } catch (e) {
      console.warn("Failed to load chat history. This could mean there is no active sprint.", e);
      statusMessage = "No active sprint. Please start a sprint first to chat.";
    }
  }

  onMount(() => {
    loadHistory();
  });

  async function scrollToBottom() {
    await tick();
    if (chatContainer) {
      chatContainer.scrollTop = chatContainer.scrollHeight;
    }
  }

  async function sendMessage() {
    if (!draft.trim() || isSending) return;

    const userMessage = draft.trim();
    draft = "";
    isSending = true;
    statusMessage = "";

    // Optimistically add user message
    messages = [...messages, { role: "user", content: userMessage }];
    await scrollToBottom();

    // Prepare an empty assistant message to receive chunks
    const assistantMessageIndex = messages.length;
    messages = [...messages, { role: "assistant", content: "" }];
    
    const onChunk = new Channel<string>();
    onChunk.onmessage = (chunk: string) => {
      messages[assistantMessageIndex].content += chunk;
      // Reassign to trigger reactivity in runes
      messages = [...messages];
      scrollToBottom();
    };

    try {
      const html: string = await invoke("chat_message", { message: userMessage, onChunk });
      // Replace the raw streamed text with the rendered HTML
      messages[assistantMessageIndex].content = html;
      messages = [...messages];
    } catch (error) {
      console.error("Chat error:", error);
      statusMessage = `Error: ${error}`;
      messages[assistantMessageIndex].content += "\n\n[Failed to complete message]";
      messages = [...messages];
    } finally {
      isSending = false;
      await scrollToBottom();
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      sendMessage();
    }
  }
</script>

<div class="chat-wrapper">
  {#if statusMessage && messages.length === 0}
    <div class="status-banner">{statusMessage}</div>
  {/if}

  <div class="messages" bind:this={chatContainer}>
    {#if messages.length === 0 && !statusMessage}
      <div class="empty-state">
        <p>No messages yet. Say hello to your sprint coach!</p>
      </div>
    {/if}

    {#each messages as msg}
      <div class="message-row {msg.role}">
        <div class="message-bubble {msg.role}">
          <div class="message-role">{msg.role === 'user' ? 'You' : 'Coach'}</div>
          {#if msg.role === 'assistant'}
            <div class="message-content md">{@html msg.content}</div>
          {:else}
            <div class="message-content">{msg.content}</div>
          {/if}
        </div>
      </div>
    {/each}
  </div>

  <div class="input-area">
    <textarea 
      bind:value={draft} 
      onkeydown={handleKeydown}
      placeholder="Type a message... (Press Enter to send)"
      disabled={isSending}
      rows="3"
    ></textarea>
    <button onclick={sendMessage} disabled={!draft.trim() || isSending} class="send-btn">
      <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <line x1="22" y1="2" x2="11" y2="13"></line>
        <polygon points="22 2 15 22 11 13 2 9 22 2"></polygon>
      </svg>
    </button>
  </div>
</div>

<style>
  .chat-wrapper {
    display: flex;
    flex-direction: column;
    height: 100vh;
    background-color: #1e1e1e;
  }

  .status-banner {
    background-color: #3a1a1a;
    color: #f48771;
    padding: 10px 20px;
    text-align: center;
    font-size: 0.9rem;
    border-bottom: 1px solid #333333;
  }

  .messages {
    flex: 1;
    overflow-y: auto;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .empty-state {
    display: flex;
    justify-content: center;
    align-items: center;
    height: 100%;
    color: #888888;
    font-size: 0.9rem;
  }

  .message-row {
    display: flex;
    width: 100%;
  }

  .message-row.user {
    justify-content: flex-end;
  }

  .message-row.assistant {
    justify-content: flex-start;
  }

  .message-bubble {
    max-width: 80%;
    padding: 12px 16px;
    border-radius: 8px;
    line-height: 1.5;
  }

  .message-bubble.user {
    background-color: #007acc;
    color: #ffffff;
    border-bottom-right-radius: 2px;
  }

  .message-bubble.assistant {
    background-color: #252526;
    color: #cccccc;
    border-bottom-left-radius: 2px;
    border: 1px solid #333333;
  }

  .message-role {
    font-size: 0.75rem;
    font-weight: 600;
    margin-bottom: 4px;
    opacity: 0.8;
  }

  .message-content {
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 0.95rem;
  }

  .message-content.md {
    white-space: normal;
  }

  .message-content.md :global(p) { margin: 0.4em 0; }
  .message-content.md :global(p:first-child) { margin-top: 0; }
  .message-content.md :global(p:last-child) { margin-bottom: 0; }
  .message-content.md :global(h1),
  .message-content.md :global(h2),
  .message-content.md :global(h3),
  .message-content.md :global(h4) {
    margin: 0.6em 0 0.3em;
    font-weight: 600;
    line-height: 1.3;
    color: #ffffff;
  }
  .message-content.md :global(h1) { font-size: 1.1rem; }
  .message-content.md :global(h2) { font-size: 1rem; }
  .message-content.md :global(h3),
  .message-content.md :global(h4) { font-size: 0.95rem; }
  .message-content.md :global(ul),
  .message-content.md :global(ol) {
    margin: 0.4em 0;
    padding-left: 1.4em;
  }
  .message-content.md :global(li) { margin: 0.2em 0; }
  .message-content.md :global(code) {
    background-color: #1e1e1e;
    border-radius: 3px;
    padding: 0.1em 0.35em;
    font-family: 'Fira Code', 'Cascadia Code', monospace;
    font-size: 0.875em;
  }
  .message-content.md :global(pre) {
    background-color: #1e1e1e;
    border: 1px solid #333333;
    border-radius: 4px;
    padding: 10px 12px;
    overflow-x: auto;
    margin: 0.5em 0;
  }
  .message-content.md :global(pre code) {
    background: none;
    padding: 0;
    font-size: 0.85em;
  }
  .message-content.md :global(blockquote) {
    border-left: 3px solid #444444;
    margin: 0.5em 0;
    padding: 0.2em 0.8em;
    color: #aaaaaa;
  }
  .message-content.md :global(a) {
    color: #4fc3f7;
    text-decoration: none;
  }
  .message-content.md :global(a:hover) { text-decoration: underline; }
  .message-content.md :global(hr) {
    border: none;
    border-top: 1px solid #333333;
    margin: 0.6em 0;
  }
  .message-content.md :global(strong) { color: #ffffff; }
  .message-content.md :global(table) {
    border-collapse: collapse;
    font-size: 0.875em;
    margin: 0.5em 0;
  }
  .message-content.md :global(th),
  .message-content.md :global(td) {
    border: 1px solid #444444;
    padding: 4px 10px;
  }
  .message-content.md :global(th) { background-color: #1e1e1e; }

  .input-area {
    padding: 16px 20px;
    background-color: #252526;
    border-top: 1px solid #333333;
    display: flex;
    gap: 12px;
    align-items: flex-end;
  }

  textarea {
    flex: 1;
    background-color: #3c3c3c;
    color: #cccccc;
    border: 1px solid #444444;
    padding: 12px;
    border-radius: 4px;
    font-size: 0.95rem;
    font-family: inherit;
    resize: none;
    outline: none;
    transition: border-color 0.15s;
  }

  textarea:focus {
    border-color: #007acc;
  }

  textarea:disabled {
    opacity: 0.7;
    cursor: not-allowed;
  }

  .send-btn {
    background-color: #007acc;
    color: white;
    border: none;
    width: 44px;
    height: 44px;
    border-radius: 4px;
    cursor: pointer;
    display: flex;
    justify-content: center;
    align-items: center;
    transition: background-color 0.15s;
    flex-shrink: 0;
    font-family: inherit;
  }

  .send-btn:hover:not(:disabled) {
    background-color: #0098ff;
  }

  .send-btn:disabled {
    background-color: #007acc80;
    cursor: not-allowed;
  }
</style>