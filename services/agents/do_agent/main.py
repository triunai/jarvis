import os
from contextlib import asynccontextmanager

import httpx
from dotenv import load_dotenv
from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware

from .analyst import router as analyst_router
from .research import router as research_router
from .openrouter import OpenRouterClient
from .supabase_client import get_supabase

load_dotenv()

@asynccontextmanager
async def lifespan(app: FastAPI):
    app.state.http = httpx.AsyncClient(timeout=30.0)
    app.state.openrouter = OpenRouterClient(
        api_key=os.getenv("OPENROUTER_API_KEY", ""),
        http=app.state.http,
    )
    app.state.jarvis_core_url = os.getenv("JARVIS_CORE_URL", "http://localhost:3001")
    app.state.searxng_url = os.getenv("SEARXNG_URL", "http://localhost:8888")
    app.state.openai_api_key = os.getenv("OPENAI_API_KEY", "")
    app.state.supabase = get_supabase()
    yield
    await app.state.http.aclose()

app = FastAPI(title="JARVIS Do Agent", version="0.1.0", lifespan=lifespan)

app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_methods=["*"],
    allow_headers=["*"],
)

app.include_router(analyst_router, prefix="/analyst", tags=["analyst"])
app.include_router(research_router, prefix="/research", tags=["research"])

@app.get("/health")
async def health():
    return {"status": "ok", "service": "jarvis-do-agent"}

def start():
    import uvicorn
    port = int(os.getenv("PORT", "3003"))
    uvicorn.run("do_agent.main:app", host="0.0.0.0", port=port, reload=True)
