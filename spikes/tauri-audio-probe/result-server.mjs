import http from 'node:http';
import fs from 'node:fs';

const PORT = 8789;
const OUT = new URL('./autotest-result.json', import.meta.url);

const server = http.createServer((req, res) => {
  if (req.method === 'OPTIONS') {
    res.writeHead(204, {
      'Access-Control-Allow-Origin': '*',
      'Access-Control-Allow-Methods': 'POST, OPTIONS',
      'Access-Control-Allow-Headers': 'Content-Type',
    });
    res.end();
    return;
  }
  if (req.method !== 'POST' || req.url !== '/result') {
    res.writeHead(404); res.end('not found'); return;
  }
  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('end', () => {
    const body = Buffer.concat(chunks).toString('utf8');
    fs.writeFileSync(OUT, body);
    console.log('RESULT ' + body);
    res.writeHead(204, { 'Access-Control-Allow-Origin': '*' }); res.end();
  });
});

server.listen(PORT, '127.0.0.1', () => console.log(JSON.stringify({ event: 'listening', port: PORT })));
