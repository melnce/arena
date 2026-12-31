import { handleCaptureGet, handleCapturePost } from "./_lib/capture-core.js";

const config = () => ({
  captureKey: process.env.ARENA_CAPTURE_KEY ?? "",
  ghToken: process.env.ARENA_CAPTURE_GH_TOKEN ?? "",
  repo: process.env.ARENA_CAPTURE_REPO ?? "melnce/arena",
  branch: process.env.ARENA_CAPTURE_BRANCH ?? "captures",
});

export async function POST(request: Request): Promise<Response> {
  return handleCapturePost(request, config(), fetch);
}

export async function GET(request: Request): Promise<Response> {
  return handleCaptureGet(request, config(), fetch);
}
