// 样例：应被 chaptune.ts-dangerous-html 命中
export function Danger({ html }: { html: string }) {
  return <div dangerouslySetInnerHTML={{ __html: html }} />;
}
