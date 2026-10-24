import http from 'node:http';

const PORT = 8793;
const MARKER = 'CHAPTUNE_CACHE_MARKER_20261022';
const BODY = Buffer.concat([Buffer.from(MARKER, 'utf8'), Buffer.alloc(1024 * 1024 - MARKER.length, 0x42)]);

http.createServer((req, res) => {
  if (req.url !== '/cache-marker.bin') { res.writeHead(404); res.end('not found'); return; }
  res.writeHead(200, {
    'Content-Type': 'application/octet-stream',
    'Content-Length': BODY.length,
    'Cache-Control': 'public, max-age=3600',
    'ETag': '"chaptune-cache-marker-v1"',
    'Access-Control-Allow-Origin': '*',
  });
  res.end(BODY);
}).listen(PORT, '127.0.0.1', () => console.log(JSON.stringify({ event: 'listening', port: PORT, marker: MARKER })));
