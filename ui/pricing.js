'use strict';
// Estimated cost from list API prices (ui/prices.json, also read by the backend for the
// weekly summary; the panel gets the table inside the state as `prices`). It is what those
// tokens would cost through the API: with a subscription (Max, Plus, Pro…) you do not pay
// per token, so it is a reference to compare with.
(() => {
  let table = [], date = '';
  const cache = new Map();
  // "Gemini 4 Neon (Medium)" → "gemini-4-neon"; "claude-opus-4-6-thinking" stays matchable.
  const norm = (m) => String(m || '').toLowerCase().replace(/\(.*?\)/g, '').trim().replace(/[\s._]+/g, '-');
  function setTable(p) {
    if (!p || !p.models || p.date + p.models.length === date + table.length) return;
    table = p.models.map((m) => ({ ...m, re: new RegExp(m.re) }));
    date = p.date;
    cache.clear();
  }
  function price(model) {
    if (!cache.has(model)) {
      const n = norm(model);
      cache.set(model, table.find((t) => t.re.test(n)) || null);
    }
    return cache.get(model);
  }
  // USD for one { in, out, cr, cw } row of a model; null when the model has no known price.
  function cost(model, r) {
    const p = price(model);
    if (!p) return null;
    return (r.in * p.i + r.out * p.o + r.cr * p.cr + r.cw * p.cw) / 1e6;
  }
  // Cost of { model: counts }: { usd, unpriced (tokens) }.
  function modelsCost(models, acc = { usd: 0, unpriced: 0 }) {
    for (const m in models || {}) {
      const r = models[m], c = cost(m, r);
      if (c == null) acc.unpriced += r.in + r.out + r.cr + r.cw; else acc.usd += c;
    }
    return acc;
  }
  // Cost of an agg { day: { model: counts } } over some days.
  function aggCost(agg, days) {
    const acc = { usd: 0, unpriced: 0 };
    if (agg) for (const d of days) modelsCost(agg[d], acc);
    return acc;
  }
  // Formatters follow the interface language (ui/js/i18n.js).
  const fmts = {};
  function fmtUsd(v) {
    if (v == null) return '—';
    const loc = window.I18n ? window.I18n.locale() : 'en-US';
    const f = fmts[loc] || (fmts[loc] = {
      small: new Intl.NumberFormat(loc, { style: 'currency', currency: 'USD', maximumFractionDigits: 2, minimumFractionDigits: 2 }),
      big: new Intl.NumberFormat(loc, { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }),
    });
    return v >= 1000 ? f.big.format(v) : f.small.format(v);
  }
  window.Pricing = { setTable, price, cost, modelsCost, aggCost, fmtUsd, norm, date: () => date };
})();
