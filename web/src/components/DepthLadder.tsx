import { useMemo } from 'react';
import type { SimSnapshot } from '../types/sim';
import { formatPrice, formatQty } from '../utils/format';

interface DepthLadderProps {
  snap: SimSnapshot | null;
  sectionNum?: string;
  title?: string;
  onSelectPrice?: (px: number, side: 0 | 1) => void;
}

export function DepthLadder({
  snap,
  sectionNum = '01',
  title = 'Order Book Ladder',
  onSelectPrice,
}: DepthLadderProps) {
  const bids = snap?.bids ?? [];
  const asks = snap?.asks ?? [];

  const { totalBidQty, totalAskQty, maxLevelQty, visLevels, visLots, twoSided, spread, bestBid, bestAsk } =
    useMemo(() => {
      const tb = bids.reduce((acc, [, q]) => acc + q, 0);
      const ta = asks.reduce((acc, [, q]) => acc + q, 0);
      let maxQ = 1;
      for (const [, q] of bids) if (q > maxQ) maxQ = q;
      for (const [, q] of asks) if (q > maxQ) maxQ = q;
      const bb = bids[0]?.[0] ?? 0;
      const ba = asks[0]?.[0] ?? 0;
      const ts = bb > 0 && ba > 0;
      return {
        totalBidQty: tb,
        totalAskQty: ta,
        maxLevelQty: maxQ,
        visLevels: bids.length + asks.length,
        visLots: tb + ta,
        twoSided: ts,
        spread: ts ? ba - bb : null,
        bestBid: bb,
        bestAsk: ba,
      };
    }, [bids, asks]);

  const asksDesc = useMemo(() => [...asks].reverse(), [asks]);

  return (
    <section className="panel">
      <div className="panel-head">
        <span>
          <span className="sec-num">{sectionNum}</span>
          {title}
        </span>
        <span
          title={`Visible top 24/side: ${visLevels} price levels (${visLots} lots). Whole book: ${snap?.bid_levels_total ?? 0} bid / ${snap?.ask_levels_total ?? 0} ask levels, ${snap?.active_orders ?? 0} resting orders.`}
        >
          {visLevels} LVL · {formatQty(visLots)} LOTS
        </span>
      </div>

      <div className="dom-wrap">
        <div className="dom-head">
          <div>BID % · QTY</div>
          <div className="dom-head-center">PRICE</div>
          <div className="dom-head-right">QTY · ASK %</div>
        </div>

        <div className="dom-scroll">
          {asksDesc.length === 0 ? (
            <div className="empty-inline down">No resting asks (one-sided book)</div>
          ) : (
            asksDesc.map(([px, qty]) => {
              const sharePct = totalAskQty > 0 ? (qty / totalAskQty) * 100 : 0;
              const barW = Math.min(100, (qty / maxLevelQty) * 100);
              return (
                <div
                  key={`a-${px}`}
                  className="dom-row"
                  role={onSelectPrice ? 'button' : undefined}
                  tabIndex={onSelectPrice ? 0 : undefined}
                  title={`Click to prefill SELL @ ${formatPrice(px)} (${formatQty(qty)} lots, ${sharePct.toFixed(1)}% of visible asks)`}
                  onClick={() => onSelectPrice?.(px, 1)}
                  onKeyDown={(e) => {
                    if (onSelectPrice && (e.key === 'Enter' || e.key === ' ')) {
                      e.preventDefault();
                      onSelectPrice(px, 1);
                    }
                  }}
                >
                  <div className="dom-cell dom-bid-cell dim" />
                  <div className="dom-cell dom-px down">{formatPrice(px)}</div>
                  <div className="dom-cell dom-ask-cell">
                    <div className="dom-bar dom-bar-ask" style={{ width: `${barW.toFixed(1)}%` }} />
                    <span className="dom-val down">{formatQty(qty)}</span>
                    <span className="dom-pct">{sharePct.toFixed(0)}%</span>
                  </div>
                </div>
              );
            })
          )}

          <div className="dom-spread-bar">
            <span className="up">B {bestBid > 0 ? formatPrice(bestBid) : '—'}</span>
            <span className="muted">
              {twoSided && snap?.mid !== null && snap?.mid !== undefined
                ? `MID ${snap.mid.toFixed(1)} · SPR ${spread}`
                : 'MID — · SPR — (1-sided)'}
            </span>
            <span className="down">A {bestAsk > 0 ? formatPrice(bestAsk) : '—'}</span>
          </div>

          {bids.length === 0 ? (
            <div className="empty-inline up">No resting bids (one-sided book)</div>
          ) : (
            bids.map(([px, qty]) => {
              const sharePct = totalBidQty > 0 ? (qty / totalBidQty) * 100 : 0;
              const barW = Math.min(100, (qty / maxLevelQty) * 100);
              return (
                <div
                  key={`b-${px}`}
                  className="dom-row"
                  role={onSelectPrice ? 'button' : undefined}
                  tabIndex={onSelectPrice ? 0 : undefined}
                  title={`Click to prefill BUY @ ${formatPrice(px)} (${formatQty(qty)} lots, ${sharePct.toFixed(1)}% of visible bids)`}
                  onClick={() => onSelectPrice?.(px, 0)}
                  onKeyDown={(e) => {
                    if (onSelectPrice && (e.key === 'Enter' || e.key === ' ')) {
                      e.preventDefault();
                      onSelectPrice(px, 0);
                    }
                  }}
                >
                  <div className="dom-cell dom-bid-cell">
                    <div className="dom-bar dom-bar-bid" style={{ width: `${barW.toFixed(1)}%` }} />
                    <span className="dom-pct">{sharePct.toFixed(0)}%</span>
                    <span className="dom-val up">{formatQty(qty)}</span>
                  </div>
                  <div className="dom-cell dom-px up">{formatPrice(px)}</div>
                  <div className="dom-cell dom-ask-cell dim" />
                </div>
              );
            })
          )}
        </div>

        <div className="dom-spread-bar" style={{ borderBottom: 'none', fontSize: 10 }}>
          <span className="up">
            ΣBID {formatQty(totalBidQty)} ({bids.length}/{snap?.bid_levels_total ?? 0})
          </span>
          <span className="dim">{snap?.active_orders ?? 0} ORD · Click row→ticket</span>
          <span className="down">
            ΣASK {formatQty(totalAskQty)} ({asks.length}/{snap?.ask_levels_total ?? 0})
          </span>
        </div>
      </div>
    </section>
  );
}
