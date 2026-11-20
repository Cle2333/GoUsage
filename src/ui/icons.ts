/**
 * 图标一律用内联 SVG 路径，逐条搬自 legacy/src/OpenCodeGoMonitor/App.xaml 的
 * StreamGeometry。**不要改用图标字体**：缺字体时按钮会显示方框。
 *
 * 原几何体是 24×24 坐标系。
 */

export const ICONS = {
  settings:
    "M 4,21 L 4,14 M 4,10 L 4,3 M 12,21 L 12,12 M 12,8 L 12,3 M 20,21 L 20,16 M 20,12 L 20,3 M 1,14 L 7,14 M 9,8 L 15,8 M 17,16 L 23,16",
  hide: "M 5,12 L 19,12",
  refresh:
    "M 23,4 L 23,10 L 17,10 M 20.49,15 A 9,9 0 1 1 18.37,5.64 L 23,10",
  close: "M 18,6 L 6,18 M 6,6 L 18,18",
} as const;

export type IconName = keyof typeof ICONS;

/** 生成一个使用当前文字颜色的描边图标。 */
export function icon(name: IconName): string {
  return `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ICONS[name]}" /></svg>`;
}
