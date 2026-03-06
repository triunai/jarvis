import { useState, useRef, useEffect } from "react";
import type { ConversationMessage } from "../types/agent";
import { useVoiceInput } from "../hooks/useVoiceInput";
import { useSpeechOutput } from "../hooks/useSpeechOutput";

const AGENT_URL = import.meta.env.VITE_AGENT_URL || "http://localhost:3003";

export function ConversationPanel({ selectedTicker }: { selectedTicker: string | null }) {
  const [messages, setMessages] = useState<ConversationMessage[]>([]);
  const [input, setInput] = useState("");
  const [loading, setLoading] = useState(false);
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const { isListening, transcript, isSupported, startListening, stopListening, resetTranscript } = useVoiceInput();
  const { speak } = useSpeechOutput();

  // Auto-scroll to bottom
  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages]);

  // Update input with voice transcript
  useEffect(() => {
    if (transcript) setInput(transcript);
  }, [transcript]);

  const sendMessage = async (text: string) => {
    if (!text.trim() || loading) return;

    const userMsg: ConversationMessage = {
      id: crypto.randomUUID(),
      role: "user",
      content: text.trim(),
      timestamp: new Date(),
    };
    setMessages(prev => [...prev, userMsg]);
    setInput("");
    resetTranscript();
    setLoading(true);

    try {
      const res = await fetch(`${AGENT_URL}/analyst/interpret`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          question: text.trim(),
          ticker: selectedTicker ?? undefined,
        }),
      });

      if (!res.ok) {
        throw new Error(await res.text());
      }

      const data = await res.json() as {
        run_id: string;
        interpretation: string;
        confidence: "high" | "medium" | "low";
        caveats: string[];
        ratios?: Record<string, number | null>;
        dcf?: Record<string, unknown>;
        portfolio_context?: Record<string, unknown>;
      };

      const assistantMsg: ConversationMessage = {
        id: crypto.randomUUID(),
        role: "assistant",
        content: data.interpretation,
        timestamp: new Date(),
        metadata: {
          run_id: data.run_id,
          confidence: data.confidence,
          caveats: data.caveats,
          ratios: data.ratios,
          dcf: data.dcf,
          portfolio_context: data.portfolio_context,
        },
      };
      setMessages(prev => [...prev, assistantMsg]);

      // Speak the response
      speak(data.interpretation);
    } catch (e) {
      const errorMsg: ConversationMessage = {
        id: crypto.randomUUID(),
        role: "assistant",
        content: `Error: ${e instanceof Error ? e.message : "Failed to get response"}`,
        timestamp: new Date(),
      };
      setMessages(prev => [...prev, errorMsg]);
    } finally {
      setLoading(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void sendMessage(input);
    }
  };

  const confidenceColor = (c?: string) => {
    if (c === "high") return "text-green-400";
    if (c === "medium") return "text-yellow-400";
    return "text-red-400";
  };

  return (
    <div className="flex flex-col h-full">
      {/* Messages area */}
      <div className="flex-1 overflow-y-auto space-y-4 p-4">
        {messages.length === 0 && (
          <div className="text-center text-zinc-500 mt-8">
            <p className="text-lg">Ask JARVIS anything</p>
            <p className="text-sm mt-1">
              Try: &ldquo;Is {selectedTicker ?? "CVX"} overvalued?&rdquo; or &ldquo;What are the key ratios for {selectedTicker ?? "CVX"}?&rdquo;
            </p>
          </div>
        )}
        {messages.map((msg) => (
          <div
            key={msg.id}
            className={`flex ${msg.role === "user" ? "justify-end" : "justify-start"}`}
          >
            <div
              className={`max-w-[80%] rounded-lg px-4 py-3 ${
                msg.role === "user"
                  ? "bg-blue-600 text-white"
                  : "bg-zinc-800 text-zinc-100"
              }`}
            >
              <p className="whitespace-pre-wrap text-sm">{msg.content}</p>
              {msg.metadata?.confidence && (
                <div className="mt-2 flex items-center gap-2 text-xs">
                  <span className={confidenceColor(msg.metadata.confidence)}>
                    {msg.metadata.confidence} confidence
                  </span>
                  {msg.metadata.caveats && msg.metadata.caveats.length > 0 && (
                    <span className="text-zinc-500">
                      {msg.metadata.caveats.length} caveat{msg.metadata.caveats.length > 1 ? "s" : ""}
                    </span>
                  )}
                </div>
              )}
            </div>
          </div>
        ))}
        {loading && (
          <div className="flex justify-start">
            <div className="bg-zinc-800 rounded-lg px-4 py-3">
              <div className="flex items-center gap-2 text-sm text-zinc-400">
                <div className="animate-pulse">Thinking...</div>
              </div>
            </div>
          </div>
        )}
        <div ref={messagesEndRef} />
      </div>

      {/* Input area */}
      <div className="border-t border-zinc-800 p-4">
        <div className="flex items-center gap-2">
          {isSupported && (
            <button
              onMouseDown={startListening}
              onMouseUp={stopListening}
              onMouseLeave={stopListening}
              className={`p-2 rounded-lg transition-colors ${
                isListening
                  ? "bg-red-600 text-white animate-pulse"
                  : "bg-zinc-800 text-zinc-400 hover:bg-zinc-700"
              }`}
              title="Hold to speak"
            >
              <svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z" />
                <path d="M19 10v2a7 7 0 0 1-14 0v-2" />
                <line x1="12" x2="12" y1="19" y2="22" />
              </svg>
            </button>
          )}
          <input
            type="text"
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={isListening ? "Listening..." : "Ask JARVIS..."}
            className="flex-1 bg-zinc-800 text-white rounded-lg px-4 py-2 text-sm placeholder-zinc-500 focus:outline-none focus:ring-1 focus:ring-blue-500"
            disabled={loading}
          />
          <button
            onClick={() => void sendMessage(input)}
            disabled={!input.trim() || loading}
            className="bg-blue-600 text-white px-4 py-2 rounded-lg text-sm font-medium disabled:opacity-50 disabled:cursor-not-allowed hover:bg-blue-500 transition-colors"
          >
            Send
          </button>
        </div>
        {isListening && (
          <p className="text-xs text-red-400 mt-1 animate-pulse">Recording... release to stop</p>
        )}
      </div>
    </div>
  );
}
