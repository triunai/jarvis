import { useState, useRef, useEffect, useCallback } from "react";
import type { ConversationMessage } from "../types/agent";
import type { ResearchResult } from "../types/research";
import { useVoiceInput } from "../hooks/useVoiceInput";
import { useSpeechOutput } from "../hooks/useSpeechOutput";

const AGENT_URL = import.meta.env.VITE_AGENT_URL || "http://localhost:3003";
const POLL_INTERVAL_MS = 2000;
const POLL_MAX_ATTEMPTS = 30;

type Mode = "analyst" | "research";

interface ResearchMessageMetadata {
  run_id: string;
  sources_count: number;
  past_research_count: number;
  confidence?: string;
  caveats?: string[];
}

function confidenceColor(c?: string): string {
  if (c === "high") return "text-emerald-400";
  if (c === "medium") return "text-amber-400";
  return "text-red-400";
}

export function ConversationPanel({
  selectedTicker,
  initialQuery,
}: {
  selectedTicker: string | null;
  initialQuery?: string | null;
}) {
  const [messages, setMessages] = useState<ConversationMessage[]>([]);
  const [input, setInput] = useState("");
  const [loading, setLoading] = useState(false);
  const [mode, setMode] = useState<Mode>("analyst");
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

  // Handle external research query (e.g. from NewsFeed click)
  useEffect(() => {
    if (initialQuery && initialQuery.trim()) {
      setMode("research");
      setInput(initialQuery);
    }
  }, [initialQuery]);

  const pollResearch = useCallback(async (runId: string): Promise<ResearchResult> => {
    let attempts = 0;
    while (attempts < POLL_MAX_ATTEMPTS) {
      await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
      const res = await fetch(`${AGENT_URL}/research/${runId}`);
      if (!res.ok) throw new Error(`Poll failed: ${res.statusText}`);
      const data = await res.json() as ResearchResult;
      if (data.status === "completed" || data.status === "failed") return data;
      attempts++;
    }
    throw new Error("Research timed out");
  }, []);

  const sendAnalystMessage = useCallback(async (text: string) => {
    const res = await fetch(`${AGENT_URL}/analyst/interpret`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        question: text,
        ticker: selectedTicker ?? undefined,
      }),
    });
    if (!res.ok) throw new Error(await res.text());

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
    setMessages((prev) => [...prev, assistantMsg]);
    speak(data.interpretation);
  }, [selectedTicker, speak]);

  const sendResearchMessage = useCallback(async (text: string) => {
    const res = await fetch(`${AGENT_URL}/research/query`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ query: text }),
    });
    if (!res.ok) throw new Error(await res.text());

    const initial = await res.json() as { run_id: string; status: string };

    // Show polling indicator update
    const result = await pollResearch(initial.run_id);
    if (result.status === "failed") throw new Error("Research agent returned failed status");

    const researchMeta: ResearchMessageMetadata = {
      run_id: result.run_id,
      sources_count: result.sources.length,
      past_research_count: result.past_research_count,
      confidence: result.confidence,
      caveats: result.caveats,
    };

    const assistantMsg: ConversationMessage = {
      id: crypto.randomUUID(),
      role: "assistant",
      content: result.summary,
      timestamp: new Date(),
      metadata: {
        run_id: result.run_id,
        confidence: result.confidence,
        caveats: result.caveats,
        ratios: undefined,
        dcf: undefined,
        portfolio_context: { _research: researchMeta as unknown },
      },
    };
    setMessages((prev) => [...prev, assistantMsg]);
  }, [pollResearch]);

  const sendMessage = useCallback(async (text: string) => {
    const trimmed = text.trim();
    if (!trimmed || loading) return;

    // Detect "research:" prefix to auto-switch mode
    let effectiveMode = mode;
    let effectiveText = trimmed;
    if (trimmed.toLowerCase().startsWith("research:")) {
      effectiveMode = "research";
      effectiveText = trimmed.slice("research:".length).trim();
      setMode("research");
    }

    const userMsg: ConversationMessage = {
      id: crypto.randomUUID(),
      role: "user",
      content: trimmed,
      timestamp: new Date(),
    };
    setMessages((prev) => [...prev, userMsg]);
    setInput("");
    resetTranscript();
    setLoading(true);

    try {
      if (effectiveMode === "research") {
        await sendResearchMessage(effectiveText);
      } else {
        await sendAnalystMessage(effectiveText);
      }
    } catch (e) {
      const errorMsg: ConversationMessage = {
        id: crypto.randomUUID(),
        role: "assistant",
        content: `Error: ${e instanceof Error ? e.message : "Failed to get response"}`,
        timestamp: new Date(),
      };
      setMessages((prev) => [...prev, errorMsg]);
    } finally {
      setLoading(false);
    }
  }, [loading, mode, resetTranscript, sendAnalystMessage, sendResearchMessage]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void sendMessage(input);
    }
  };

  const isResearchMessage = (msg: ConversationMessage): boolean => {
    return !!(msg.metadata?.portfolio_context?.["_research"]);
  };

  const getResearchMeta = (msg: ConversationMessage): ResearchMessageMetadata | null => {
    const meta = msg.metadata?.portfolio_context?.["_research"];
    if (!meta || typeof meta !== "object") return null;
    return meta as ResearchMessageMetadata;
  };

  return (
    <div className="flex flex-col h-full">
      {/* Mode toggle header */}
      <div className="border-b border-zinc-800 px-4 py-2 flex items-center gap-2">
        <span className="text-xs text-zinc-500 mr-1">Mode:</span>
        {(["analyst", "research"] as Mode[]).map((m) => (
          <button
            key={m}
            onClick={() => setMode(m)}
            className={`text-xs px-2.5 py-1 rounded-md transition-colors ${
              mode === m
                ? "bg-blue-600 text-white"
                : "bg-zinc-800 text-zinc-400 hover:bg-zinc-700"
            }`}
          >
            {m === "analyst" ? "Analyst" : "Research"}
          </button>
        ))}
        {mode === "research" && (
          <span className="ml-auto text-xs text-zinc-600">Prefix: research:</span>
        )}
      </div>

      {/* Messages area */}
      <div className="flex-1 overflow-y-auto space-y-4 p-4">
        {messages.length === 0 && (
          <div className="text-center text-zinc-500 mt-8">
            <p className="text-lg">
              {mode === "research" ? "Deep Research" : "Ask JARVIS anything"}
            </p>
            <p className="text-sm mt-1">
              {mode === "research"
                ? 'Try: "What is the geopolitical risk to Hormuz traffic?"'
                : `Try: "Is ${selectedTicker ?? "CVX"} overvalued?"`}
            </p>
            <p className="text-xs mt-2 text-zinc-600">
              Prefix with <code className="bg-zinc-800 px-1 rounded">research:</code> to switch modes mid-conversation
            </p>
          </div>
        )}

        {messages.map((msg) => {
          const researchMeta = isResearchMessage(msg) ? getResearchMeta(msg) : null;
          return (
            <div
              key={msg.id}
              className={`flex ${msg.role === "user" ? "justify-end" : "justify-start"}`}
            >
              <div
                className={`max-w-[85%] rounded-lg px-4 py-3 ${
                  msg.role === "user"
                    ? "bg-blue-600 text-white"
                    : "bg-zinc-800 text-zinc-100"
                }`}
              >
                <p className="whitespace-pre-wrap text-sm">{msg.content}</p>

                {/* Analyst metadata */}
                {msg.metadata?.confidence && !researchMeta && (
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

                {/* Research metadata */}
                {researchMeta && (
                  <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
                    <span className="text-zinc-500">
                      {researchMeta.sources_count} source{researchMeta.sources_count !== 1 ? "s" : ""}
                    </span>
                    {researchMeta.past_research_count > 0 && (
                      <span className="text-zinc-500">
                        + {researchMeta.past_research_count} past
                      </span>
                    )}
                    {researchMeta.confidence && (
                      <span className={confidenceColor(researchMeta.confidence)}>
                        {researchMeta.confidence} confidence
                      </span>
                    )}
                  </div>
                )}
              </div>
            </div>
          );
        })}

        {loading && (
          <div className="flex justify-start">
            <div className="bg-zinc-800 rounded-lg px-4 py-3">
              <div className="flex items-center gap-2 text-sm text-zinc-400">
                {mode === "research" ? (
                  <>
                    <div className="w-4 h-4 border border-zinc-600 border-t-blue-500 rounded-full animate-spin" />
                    <span>Researching...</span>
                  </>
                ) : (
                  <div className="animate-pulse">Thinking...</div>
                )}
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
            placeholder={
              isListening
                ? "Listening..."
                : mode === "research"
                ? "Research query..."
                : "Ask JARVIS..."
            }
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
