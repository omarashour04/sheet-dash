// Turns one ChartView into ECharts options. Thin marks, faint gridlines, one axis, one colour per series.
import * as echarts from 'echarts/core';
import { BarChart, LineChart, PieChart, ScatterChart } from 'echarts/charts';
import { GridComponent, LegendComponent, MarkAreaComponent, TooltipComponent } from 'echarts/components';
import { LabelLayout } from 'echarts/features';
import { CanvasRenderer } from 'echarts/renderers';
import * as format from './format';
import { t } from './i18n';
import type { ChartView, Item } from './types';

echarts.use([BarChart, LineChart, PieChart, ScatterChart, GridComponent, LegendComponent, MarkAreaComponent, TooltipComponent, LabelLayout, CanvasRenderer]);

export { echarts };

const DIM = 0.3;

export interface Theme {
  ink: string;
  soft: string;
  grid: string;
  surface: string;
  series: string[];
  other: string;
  font: string;
}

export function readTheme(): Theme {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string) => css.getPropertyValue(name).trim();
  return {
    ink: v('--ink'),
    soft: v('--soft'),
    grid: v('--rule'),
    surface: v('--sheet'),
    series: [v('--c1'), v('--c2'), v('--c3'), v('--c4'), v('--c5')],
    other: v('--soft'),
    font: v('--text'),
  };
}

const escape = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/** A tooltip row: a colour chip, a name and a value. Cell text is always escaped. */
const row = (color: string, name: string, value: string) =>
  `<div class="tip-row"><i style="background:${color}"></i><span>${escape(name)}</span><b>${escape(value)}</b></div>`;

const shorten = (s: string, max: number) => (s.length > max ? `${s.slice(0, max - 1)}…` : s);

export interface Options {
  theme: Theme;
  rtl: boolean;
  animate: boolean;
  width: number;
}

export function option(view: ChartView, { theme, rtl, animate, width }: Options): echarts.EChartsCoreOption {
  const color = (slot: number) => theme.series[slot] ?? theme.other;
  /** The one colour of a chart with a single series. */
  const own = color(view.color ?? 0);
  const anySelected = view.items.some((i) => i.selected);
  const opacity = (item: Item | undefined) => (anySelected && item && !item.selected ? DIM : 1);
  const show = (v: number | null | undefined) => format.value(v, view.unit);
  const short = (v: number | null | undefined) => (v === null || v === undefined ? '' : format.withUnit(format.compact(v), { percent: view.unit.percent, currency: '' }));
  const labels = view.items.map((i) => i.label);
  const values = view.series[0]?.values ?? [];
  const style = view.style;

  const base = {
    animation: animate,
    animationDuration: 800,
    animationDurationUpdate: 500,
    animationEasing: 'cubicOut' as const,
    textStyle: { fontFamily: theme.font, color: theme.ink },
  };
  const tooltip = {
    confine: true,
    backgroundColor: theme.surface,
    borderColor: theme.ink,
    borderWidth: 2,
    borderRadius: 0,
    textStyle: { color: theme.ink, fontFamily: theme.font, fontSize: 13 },
    transitionDuration: animate ? 0.2 : 0,
  };
  const axisText = { color: theme.soft, fontSize: 12, hideOverlap: true };
  const valueAxis = (unit = view.unit) => ({
    type: 'value' as const,
    axisLabel: { ...axisText, formatter: (v: number) => format.withUnit(format.compact(v), { percent: unit.percent, currency: '' }) },
    splitLine: { lineStyle: { color: theme.grid, width: 1 } },
  });
  const categoryAxis = (data: string[]) => ({
    type: 'category' as const,
    data,
    axisTick: { show: false },
    axisLine: { lineStyle: { color: theme.grid } },
    axisLabel: axisText,
  });
  const grid = { left: 4, right: 8, top: 24, bottom: 4, containLabel: true };
  const legend = { itemWidth: 10, itemHeight: 10, icon: 'rect', textStyle: { color: theme.ink, fontSize: 12 }, formatter: (s: string) => shorten(s, 24) };
  const single = (name: string) => ({
    ...tooltip,
    trigger: 'item' as const,
    formatter: (p: { dataIndex: number }) => {
      const share = view.items[p.dataIndex]?.share;
      const part = share === null || share === undefined ? '' : row('transparent', t('share'), format.share(share));
      return `<div class="tip-head">${escape(labels[p.dataIndex])}</div>${row(own, name, show(values[p.dataIndex]))}${part}`;
    },
  });

  if (view.kind === 'scatter') {
    const axis = (name: string, unit = view.unit) => ({
      ...valueAxis(unit),
      name,
      nameTextStyle: { color: theme.soft, fontSize: 12 },
      scale: true,
    });
    return {
      ...base,
      grid: { left: 8, right: 16, top: 30, bottom: 26, containLabel: true },
      tooltip: {
        ...tooltip,
        trigger: 'item',
        formatter: (p: { value: [number, number] }) => `${row(own, view.x_name, format.value(p.value[0], view.x_unit))}${row(own, view.y_name, show(p.value[1]))}`,
      },
      xAxis: { ...axis(view.x_name, view.x_unit), nameLocation: 'middle', nameGap: 26, inverse: rtl },
      yAxis: { ...axis(view.y_name), position: rtl ? 'right' : 'left', nameLocation: 'end', nameTextStyle: { color: theme.soft, fontSize: 12, align: rtl ? 'right' : 'left' } },
      series: [{ type: 'scatter', symbolSize: 8, data: view.points, itemStyle: { color: own, opacity: 0.65, borderColor: theme.surface, borderWidth: 1 } }],
    };
  }

  if (style === 'donut' || style === 'pie') {
    const written = view.labels ?? true;
    return {
      ...base,
      tooltip: {
        ...tooltip,
        trigger: 'item',
        formatter: (p: { dataIndex: number }) => {
          const item = view.items[p.dataIndex];
          return `<div class="tip-head">${escape(item.label)}</div>${row(color(item.color), view.y_name, show(values[p.dataIndex]))}${item.share === null ? '' : row('transparent', t('share'), format.share(item.share))}`;
        },
      },
      legend: { ...legend, bottom: 0 },
      series: [
        {
          type: 'pie',
          radius: style === 'donut' ? ['48%', '70%'] : [0, '70%'],
          center: ['50%', '44%'],
          avoidLabelOverlap: true,
          universalTransition: true,
          itemStyle: { borderColor: theme.surface, borderWidth: 2 },
          label: {
            show: written,
            color: theme.ink,
            fontSize: 12,
            formatter: (p: { dataIndex: number }) => {
              const s = view.items[p.dataIndex]?.share;
              return s === null || s === undefined ? '' : format.share(s);
            },
          },
          labelLine: { show: written, length: 8, length2: 6, lineStyle: { color: theme.grid } },
          data: view.items.map((item, i) => ({ name: item.label, value: values[i], itemStyle: { color: color(item.color), opacity: opacity(item) } })),
        },
      ],
    };
  }

  // Horizontal bars.
  if (style === 'bars') {
    const room = Math.max(60, Math.min(170, width * 0.28));
    const written = view.labels ?? true;
    return {
      ...base,
      grid: { ...grid, top: 4, right: rtl ? 8 : written ? 70 : 8, left: rtl && written ? 70 : 4 },
      tooltip: single(view.y_name),
      xAxis: { ...valueAxis(), inverse: rtl, axisLabel: { show: !written, ...axisText }, splitLine: { show: !written, lineStyle: { color: theme.grid } } },
      yAxis: {
        ...categoryAxis(labels),
        inverse: true,
        position: rtl ? 'right' : 'left',
        triggerEvent: true,
        axisLabel: { ...axisText, color: theme.ink, width: room, overflow: 'truncate' },
      },
      series: [
        {
          type: 'bar',
          barMaxWidth: 24,
          barCategoryGap: '28%',
          universalTransition: true,
          data: values.map((v, i) => ({
            value: v,
            itemStyle: { color: own, opacity: opacity(view.items[i]), borderRadius: (v ?? 0) < 0 !== rtl ? [4, 0, 0, 4] : [0, 4, 4, 0] },
          })),
          label: { show: written, position: rtl ? 'left' : 'right', color: theme.ink, fontSize: 12, formatter: (p: { dataIndex: number }) => show(values[p.dataIndex]) },
        },
      ],
    };
  }

  // What is left is drawn along a horizontal axis: columns, a line or a filled line.
  const columns = style === 'columns';
  const stacked = view.kind === 'stacked';
  const histogram = view.kind === 'histogram';
  const clickable = view.kind === 'bars' || view.kind === 'donut';
  const written = view.labels ?? (view.kind === 'compare' && values.length <= 8);
  const marked: [{ xAxis: number }, { xAxis: number }][] = [];
  if (view.kind === 'trend') {
    view.items.forEach((item, i) => {
      if (item.selected) marked.push([{ xAxis: i }, { xAxis: i }]);
    });
  }
  const valueLabel = (list: (number | null)[]) => ({
    show: written,
    position: 'top' as const,
    color: theme.ink,
    fontSize: 11,
    formatter: (p: { dataIndex: number }) => short(list[p.dataIndex]),
  });

  const series = view.series.map((s) => {
    const paint = stacked ? color(s.color) : own;
    const faded = (i: number) => (s.dimmed ? DIM : opacity(view.items[i]));
    const common = { name: s.name, universalTransition: true, label: valueLabel(s.values), labelLayout: { hideOverlap: true } };
    if (columns) {
      return {
        ...common,
        type: 'bar',
        ...(stacked ? { stack: 'all', label: { ...common.label, position: 'inside' } } : {}),
        ...(histogram ? { barCategoryGap: '2px' } : { barMaxWidth: 24 }),
        itemStyle: stacked ? { color: paint, borderColor: theme.surface, borderWidth: 1 } : { color: paint, borderRadius: [4, 4, 0, 0] },
        data: s.values.map((v, i) => ({ value: v, itemStyle: { opacity: faded(i) } })),
      };
    }
    return {
      ...common,
      type: 'line',
      ...(stacked && style === 'area' ? { stack: 'all' } : {}),
      data: s.values.map((v, i) => ({ value: v, itemStyle: { opacity: faded(i) } })),
      symbol: 'circle',
      symbolSize: 8,
      showSymbol: s.values.length <= 36,
      lineStyle: { width: 2, color: paint, opacity: s.dimmed ? DIM : 1 },
      itemStyle: { color: paint, borderColor: theme.surface, borderWidth: 2 },
      ...(style === 'area' ? { areaStyle: { color: paint, opacity: stacked ? 0.55 : 0.12 } } : {}),
      ...(view.kind === 'trend'
        ? {
            markArea: {
              silent: true,
              itemStyle: { color: paint, opacity: 0.16, borderColor: paint, borderWidth: 1 },
              data: marked.length ? [[marked[0][0], marked[marked.length - 1][1]]] : [],
            },
          }
        : {}),
    };
  });

  const overTime = view.kind === 'trend' || stacked;
  return {
    ...base,
    grid: { ...grid, top: stacked ? 36 : 24 },
    ...(stacked ? { legend: { ...legend, top: 0 } } : {}),
    tooltip:
      overTime || !columns
        ? {
            ...tooltip,
            trigger: 'axis',
            axisPointer: columns ? { type: 'shadow', shadowStyle: { color: theme.grid, opacity: 0.35 } } : { type: 'line', lineStyle: { color: theme.soft, width: 1 } },
            formatter: (p: { dataIndex: number }[]) =>
              `<div class="tip-head">${escape(labels[p[0].dataIndex])}</div>${view.series.map((s) => row(stacked ? color(s.color) : own, stacked ? s.name : view.y_name, show(s.values[p[0].dataIndex]))).join('')}`,
          }
        : single(view.y_name),
    xAxis: {
      ...categoryAxis(labels),
      inverse: rtl,
      triggerEvent: clickable,
      boundaryGap: columns,
      axisLabel: overTime ? axisText : { ...axisText, width: 90, overflow: 'truncate' },
    },
    yAxis: { ...valueAxis(), position: rtl ? 'right' : 'left' },
    series,
  };
}
