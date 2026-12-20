import { useEffect, useState } from "react";
import { couponsApi, today, type Coupon } from "../lib/coupons";
import { errorText } from "../lib/api";
import { parseAmount } from "../lib/dlcView";
import { formatPrice } from "../lib/format";
import { useI18n } from "../i18n";

/** Store names as the Compare panel shows them (free text is accepted too). */
const STORES = ["Steam", "GOG", "Epic Game Store", "Humble Store", "Fanatical", "Nuuvem", "GreenManGaming", "GamersGate", "WinGameStore", "Microsoft Store", "Ubisoft Store", "EA Store"];
const CURRENCIES = ["BRL", "USD", "EUR", "GBP", "ARS", "MXN", "CAD", "AUD", "JPY"];

const empty = (currency: string): Coupon => ({
  id: null, store: "", kind: "percent", value: 0, currency, minPurchase: null, expires: null, code: "", note: "",
});

export default function Coupons() {
  const { t, lang } = useI18n();
  const [list, setList] = useState<Coupon[]>([]);
  const [form, setForm] = useState<Coupon>(empty("BRL"));
  const [valueText, setValueText] = useState("");
  const [minText, setMinText] = useState("");
  const [err, setErr] = useState("");

  const load = () => couponsApi.list().then(setList).catch((e) => setErr(errorText(e, t)));
  useEffect(() => { load(); }, []);

  function edit(c: Coupon) {
    // Percent coupons are stored without a currency; the selector must show what will be saved.
    setForm({ ...c, currency: c.currency ?? "BRL" });
    setValueText(c.kind === "percent" ? String(c.value) : String(c.value / 100));
    setMinText(c.minPurchase != null ? String(c.minPurchase / 100) : "");
    setErr("");
  }
  function reset() { setForm(empty(form.currency ?? "BRL")); setValueText(""); setMinText(""); }

  async function save() {
    setErr("");
    const value = form.kind === "percent" ? Math.round(Number(valueText.replace(",", "."))) : parseAmount(valueText);
    const min = minText.trim() ? parseAmount(minText) : null;
    const needsCurrency = form.kind === "fixed" || min != null;
    try {
      await couponsApi.save({ ...form, value, minPurchase: min, currency: needsCurrency ? (form.currency ?? "BRL") : null, expires: form.expires || null });
      reset();
      await load();
    } catch (e) { setErr(errorText(e, t)); }
  }
  async function remove(id: number) {
    try { await couponsApi.remove(id); if (form.id === id) reset(); await load(); } catch (e) { setErr(errorText(e, t)); }
  }

  const day = today();
  const describe = (c: Coupon) =>
    c.kind === "percent" ? `-${c.value}%` : `-${formatPrice(c.value, c.currency ?? "USD", lang)}`;

  return (
    <section>
      <p className="help">{t("coupons.help")}</p>
      <div className="controls">
        <label className="inline">
          {t("coupons.store")}
          <input list="coupon-stores" value={form.store} onChange={(e) => setForm({ ...form, store: e.target.value })} maxLength={60} />
          <datalist id="coupon-stores">{STORES.map((s) => <option key={s} value={s} />)}</datalist>
        </label>
        <label className="inline">
          {t("coupons.kind")}
          <select value={form.kind} onChange={(e) => setForm({ ...form, kind: e.target.value as Coupon["kind"] })}>
            <option value="percent">{t("coupons.percent")}</option>
            <option value="fixed">{t("coupons.fixed")}</option>
          </select>
        </label>
        <label className="inline">
          {form.kind === "percent" ? t("coupons.valuePercent") : t("coupons.valueAmount")}
          <input className="price-input" inputMode="decimal" value={valueText} onChange={(e) => setValueText(e.target.value)} />
        </label>
        <label className="inline">
          {t("coupons.minPurchase")}
          <input className="price-input" inputMode="decimal" value={minText} onChange={(e) => setMinText(e.target.value)} />
        </label>
        {(form.kind === "fixed" || minText.trim() !== "") && (
          <label className="inline">
            {t("coupons.currency")}
            <select value={form.currency ?? "BRL"} onChange={(e) => setForm({ ...form, currency: e.target.value })}>
              {CURRENCIES.map((c) => <option key={c} value={c}>{c}</option>)}
            </select>
          </label>
        )}
        <label className="inline">
          {t("coupons.expires")}
          <input type="date" value={form.expires ?? ""} onChange={(e) => setForm({ ...form, expires: e.target.value || null })} />
        </label>
        <label className="inline">
          {t("coupons.code")}
          <input value={form.code} onChange={(e) => setForm({ ...form, code: e.target.value })} maxLength={60} />
        </label>
        <label className="inline">
          {t("coupons.note")}
          <input value={form.note} onChange={(e) => setForm({ ...form, note: e.target.value })} maxLength={200} />
        </label>
        <button onClick={save} disabled={!form.store.trim() || !valueText.trim()}>{form.id != null ? t("coupons.update") : t("coupons.add")}</button>
        {form.id != null && <button className="link" onClick={reset}>{t("coupons.cancel")}</button>}
      </div>
      {err && <p className="error">{err}</p>}
      {list.length === 0 ? <p className="help">{t("coupons.empty")}</p> : (
        <table>
          <thead><tr>
            <th>{t("coupons.store")}</th><th>{t("coupons.discount")}</th><th>{t("coupons.minPurchase")}</th>
            <th>{t("coupons.expires")}</th><th>{t("coupons.code")}</th><th>{t("coupons.note")}</th><th />
          </tr></thead>
          <tbody>
            {list.map((c) => {
              const expired = c.expires != null && c.expires < day;
              return (
                <tr key={c.id} className={expired ? "muted" : ""}>
                  <td>{c.store}</td>
                  <td>{describe(c)}</td>
                  <td>{c.minPurchase != null && c.currency ? formatPrice(c.minPurchase, c.currency, lang) : "—"}</td>
                  <td>{c.expires ? new Date(c.expires + "T00:00:00").toLocaleDateString(lang) : "—"}{expired && <span className="badge warn">{t("coupons.expired")}</span>}</td>
                  <td>{c.code}</td>
                  <td>{c.note}</td>
                  <td className="actions">
                    <button className="link" onClick={() => edit(c)}>{t("coupons.edit")}</button>
                    <button className="link" onClick={() => c.id != null && remove(c.id)}>{t("coupons.delete")}</button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </section>
  );
}
