// Cloudflare Pages advanced-mode Worker.
//
// The dev server (viewer/scripts/serve.py) exposes a small read-only API backed by the
// external library directory. Pages is a static host, so this Worker maps those same URLs
// onto the files build_site.py laid out:
//
//   /api/library             -> /api/library.json
//   /api/charts              -> /api/charts.json
//   /api/chart?path=<rel>    -> /fumens/<rel>
//   /library/cover/<dir>     -> /fumens/<dir>/cover.png
//   /library/audio/<dir>.ogg -> /fumens/<dir>/audio.ogg
//   /library/sfx/<file>      -> /sfx/<file>
//   /library/jacket/<n>.png  -> /jackets/<n>.png (legacy layout; 404 when absent)
//
// Everything else is served from the static assets unchanged. Keeping the mapping here
// means main.js, serve.py and this Worker all speak the same URL contract.

const SAFE_SEGMENT = /^[^/\\.][^/\\]*$/;

// Reject absolute paths, backslashes, hidden names and `..` before a segment reaches the
// asset layer. Assets can only be read from the deployed directory anyway, but a rejected
// segment gives a clean 404 instead of relying on URL normalisation.
function safeSegments(value) {
  if (typeof value !== 'string' || value.length === 0) return null;
  if (value.startsWith('/') || value.includes('\\')) return null;
  const out = [];
  for (const raw of value.split('/')) {
    let segment;
    try {
      segment = decodeURIComponent(raw);
    } catch {
      return null;
    }
    if (!SAFE_SEGMENT.test(segment)) return null;
    out.push(encodeURIComponent(segment));
  }
  return out.join('/');
}

// Returns a URL to serve, null for a hard 404, or undefined to serve the request as-is.
function mapAsset(url) {
  const path = url.pathname;
  if (path === '/api/library') return new URL('/api/library.json', url);
  if (path === '/api/charts') return new URL('/api/charts.json', url);
  if (path === '/api/chart') {
    const chart = safeSegments(url.searchParams.get('path') || '');
    if (!chart || !chart.endsWith('.json')) return null;
    return new URL(`/fumens/${chart}`, url);
  }
  let match = path.match(/^\/library\/cover\/([^/]+)$/);
  if (match) {
    const dir = safeSegments(match[1]);
    return dir ? new URL(`/fumens/${dir}/cover.png`, url) : null;
  }
  match = path.match(/^\/library\/audio\/([^/]+)\.ogg$/);
  if (match) {
    const dir = safeSegments(match[1]);
    return dir ? new URL(`/fumens/${dir}/audio.ogg`, url) : null;
  }
  match = path.match(/^\/library\/sfx\/([^/]+)$/);
  if (match) {
    const file = safeSegments(match[1]);
    return file ? new URL(`/sfx/${file}`, url) : null;
  }
  match = path.match(/^\/library\/jacket\/([^/]+)\.png$/);
  if (match) {
    const name = safeSegments(match[1]);
    return name ? new URL(`/jackets/${name}.png`, url) : null;
  }
  return undefined;
}

// Frontend files and the index must revalidate so a new deploy is visible immediately.
// Library assets are content-addressed by path and change rarely, so an hour of browser
// cache is safe; the Pages edge keeps its own copy regardless.
function cacheControl(pathname) {
  if (
    pathname === '/' ||
    pathname === '/index.html' ||
    pathname === '/main.js' ||
    pathname === '/style.css' ||
    pathname.startsWith('/api/') ||
    pathname.startsWith('/pkg/')
  ) {
    return 'no-cache';
  }
  if (
    pathname.startsWith('/fumens/') ||
    pathname.startsWith('/library/') ||
    pathname.startsWith('/sfx/') ||
    pathname.startsWith('/anim/') ||
    pathname.startsWith('/skin/') ||
    pathname.startsWith('/jackets/') ||
    pathname.startsWith('/charts/')
  ) {
    return 'public, max-age=3600';
  }
  return 'no-cache';
}

function withHeaders(response, pathname) {
  const headers = new Headers(response.headers);
  headers.set('Cache-Control', cacheControl(pathname));
  headers.set('X-Robots-Tag', 'noindex, nofollow');
  headers.set('X-Content-Type-Options', 'nosniff');
  headers.set('Referrer-Policy', 'no-referrer');
  if (pathname === '/api/library' || pathname === '/api/charts') {
    headers.set('Content-Type', 'application/json; charset=utf-8');
  }
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const target = mapAsset(url);
    if (target === null) {
      return withHeaders(new Response('not found\n', { status: 404 }), url.pathname);
    }
    const assetRequest = new Request(target ?? url, {
      method: request.method,
      headers: request.headers,
      redirect: 'manual',
    });
    const response = await env.ASSETS.fetch(assetRequest);
    return withHeaders(response, url.pathname);
  },
};
