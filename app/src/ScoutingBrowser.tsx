// The Scouting tab: an assistant scout. Its sections stand in four groups: transfers (a signing planned before it is
// made, advice for a position and roles, the market's opportunities, players like a given one), the squad (the best
// eleven for the tactic, how deep it is line by line, the players it would let go), youth (wonderkids, the club's youth
// intakes, who can be edited there, and where the best youngsters come from) and the user's watch lists. Any player it
// finds can be compared with the club's best player at his position, or written up in a scout report.
//
// The overview of the club is read when the tab is first shown and again when the data changed; the lists are asked
// for as their briefs change.

import {
  type FunctionComponent,
  type KeyboardEvent,
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { playersByUid, scoutingOverview } from "./editing";
import { describeError, formatMoney, formatNumber, formatWage } from "./format";
import { appText, competitionsText, scoutingText as text, wagePerPeriodShort } from "./labels";
import { ClubLogo, PICTURE_SIZE, WithPicture } from "./Picture";
import { PlayerDialog } from "./PlayerProfile";
import { isRecord, restored, useSnapshot } from "./restore";
import { ScoutCompare } from "./ScoutCompare";
import { ScoutDepartures, DEPARTURE_FILTERS, type DepartureFilter } from "./ScoutDepartures";
import { DEPTH_VIEWS, type DepthView, ScoutDepth } from "./ScoutDepth";
import {
  DEFAULT_OPPORTUNITY_BRIEF,
  OPPORTUNITY_KINDS,
  type OpportunityBrief,
  ScoutOpportunities,
} from "./ScoutOpportunities";
import type { CompareAsk, ReportAsk } from "./ScoutParts";
import { foreignLimit, type PlanAsk, type PlannerBrief, ScoutPlanner } from "./ScoutPlanner";
import { QUALITY_VIEWS, type QualityView, ScoutQuality } from "./ScoutQuality";
import {
  type Brief,
  DEFAULT_BRIEF,
  defaultPosition,
  PURPOSES,
  ScoutRecommendations,
} from "./ScoutRecommendations";
import { ScoutReport } from "./ScoutReport";
import { DEFAULT_SIMILAR_BRIEF, ScoutSimilar, type SimilarBrief } from "./ScoutSimilar";
import { ScoutTactic } from "./ScoutTactic";
import { ScoutWatch, type WatchShown } from "./ScoutWatch";
import {
  DEFAULT_WONDERKID_BRIEF,
  ScoutWonderkids,
  WONDERKID_ORDERS,
  type WonderkidBrief,
} from "./ScoutWonderkids";
import { ScoutYouth } from "./ScoutYouth";
import { useShownVersion } from "./shownVersion";
import type { FmDate, LimitCount, PlayerSummary, ScoutingOverview } from "./types";
import { saySomething, useWatch } from "./watch";

type ScoutTab =
  | "planner"
  | "recommend"
  | "opportunities"
  | "similar"
  | "tactic"
  | "depth"
  | "departures"
  | "wonderkids"
  | "youth"
  | "quality"
  | "watch";

type ScoutGroup = "transfers" | "squad" | "youth" | "watch";

/** The groups, each with its sections: the first is the one it opens on. */
const GROUPS: Record<ScoutGroup, readonly ScoutTab[]> = {
  transfers: ["planner", "recommend", "opportunities", "similar"],
  squad: ["tactic", "depth", "departures"],
  youth: ["wonderkids", "youth", "quality"],
  watch: ["watch"],
};
const GROUP_IDS = Object.keys(GROUPS) as ScoutGroup[];
const TABS: readonly ScoutTab[] = GROUP_IDS.flatMap((group) => GROUPS[group]);

const groupOf = (tab: ScoutTab): ScoutGroup => GROUP_IDS.find((group) => GROUPS[group].includes(tab)) ?? "transfers";

/** Moves a row of tabs with the arrow keys: `pick` the one after or before, and gives it the focus. */
function onArrows<T extends string>(event: KeyboardEvent<HTMLElement>, all: readonly T[], at: T, pick: (id: T) => void) {
  const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
  if (step !== 0) {
    const next = all[(all.indexOf(at) + step + all.length) % all.length];
    pick(next);
    event.currentTarget.parentElement?.querySelector<HTMLElement>(`[data-id="${next}"]`)?.focus();
  }
}

const sameProps = <P extends object>(before: P, now: P) =>
  (Object.keys(now) as (keyof P)[]).every((key) => Object.is(before[key], now[key]));

/**
 * A section that stays in the page once it was on show: drawn again only when something it is given changes, and not at
 * all while it is hidden. What changed meanwhile it takes in when it is next shown.
 */
const kept = <P extends { hidden: boolean }>(section: FunctionComponent<P>) =>
  memo(section, (before, now) => (before.hidden && now.hidden) || sameProps(before, now));

const Planner = kept(ScoutPlanner);
const Recommendations = kept(ScoutRecommendations);
const Opportunities = kept(ScoutOpportunities);
const Similar = kept(ScoutSimilar);
const Kids = kept(ScoutWonderkids);
const Youth = kept(ScoutYouth);
const Quality = kept(ScoutQuality);
const Tactic = memo(ScoutTactic);
const Depth = memo(ScoutDepth);
const Departures = memo(ScoutDepartures);
const Watch = memo(ScoutWatch);

/** A section's brief, what changes a part of it, and what sets it anew. */
function useBrief<T extends object>(from: T) {
  const [brief, setBrief] = useState(from);
  const patch = useCallback((part: Partial<T>) => setBrief((old) => ({ ...old, ...part })), []);
  return [brief, patch, setBrief] as const;
}

/** What was saved before the language was switched; a start from scratch for what is missing or wrong. */
interface Saved {
  tab: ScoutTab;
  brief: Brief;
  departures: DepartureFilter;
  opportunities: OpportunityBrief;
  similar: SimilarBrief;
  depthView: DepthView;
  planner: PlannerBrief;
  wonderkids: WonderkidBrief;
  quality: QualityView;
}

const readText = (value: unknown): string => (typeof value === "string" ? value : "");

function readSaved(value: unknown): Saved {
  const saved = isRecord(value) ? value : {};
  const brief = isRecord(saved.brief) ? saved.brief : {};
  const opportunities = isRecord(saved.opportunities) ? saved.opportunities : {};
  const similar = isRecord(saved.similar) ? saved.similar : {};
  const planner = isRecord(saved.planner) ? saved.planner : {};
  return {
    tab: TABS.find((tab) => tab === saved.tab) ?? "planner",
    departures: DEPARTURE_FILTERS.find((filter) => filter === saved.departures) ?? "all",
    depthView: DEPTH_VIEWS.find((view) => view === saved.depthView) ?? "pitch",
    brief: {
      position: readText(brief.position),
      inPossession: readText(brief.inPossession),
      outOfPossession: readText(brief.outOfPossession),
      purpose: PURPOSES.find((purpose) => purpose === brief.purpose) ?? DEFAULT_BRIEF.purpose,
      minAge: readText(brief.minAge),
      maxAge: readText(brief.maxAge),
      maxFee: readText(brief.maxFee),
      minProbability: readText(brief.minProbability),
      noFreeAgents: brief.noFreeAgents === true,
    },
    opportunities: {
      kind: OPPORTUNITY_KINDS.find((kind) => kind === opportunities.kind) ?? DEFAULT_OPPORTUNITY_BRIEF.kind,
      position: readText(opportunities.position),
      maxAge: readText(opportunities.maxAge),
      maxFee: readText(opportunities.maxFee),
      betterOnly: opportunities.betterOnly === true,
    },
    similar: {
      uid: typeof similar.uid === "number" ? similar.uid : null,
      name: readText(similar.name),
      position: readText(similar.position),
      cheaper: similar.cheaper === true,
      younger: similar.younger === true,
      maxFee: readText(similar.maxFee),
    },
    planner: {
      withinBudget: planner.withinBudget !== false,
      better: planner.better !== false,
      maxAge: readText(planner.maxAge),
    },
    wonderkids: readWonderkids(saved.wonderkids),
    quality: QUALITY_VIEWS.find((view) => view === saved.quality) ?? "nations",
  };
}

function readWonderkids(value: unknown): WonderkidBrief {
  if (!isRecord(value)) {
    return DEFAULT_WONDERKID_BRIEF;
  }
  const club = isRecord(value.club) && typeof value.club.uid === "number" ? value.club : null;
  return {
    position: readText(value.position),
    maxAge: readText(value.maxAge),
    minPotential: readText(value.minPotential),
    nation: typeof value.nation === "number" ? value.nation : null,
    club: club === null ? null : { uid: club.uid as number, name: readText(club.name) },
    withinBudget: value.withinBudget === true,
    onlyNew: value.onlyNew === true,
    order: WONDERKID_ORDERS.find((order) => order === value.order) ?? DEFAULT_WONDERKID_BRIEF.order,
  };
}

/** What another part of the app asks the tab to show. Each ask is an object of its own: the same can be asked twice. */
export interface ScoutAsk {
  watch: true;
}

function ScoutingBrowserView({
  version,
  active,
  gameDate,
  ask,
}: {
  version: number;
  active: boolean;
  /** The in-game date, for the scout reports. */
  gameDate: FmDate | null;
  /** Shows the notices of the watch lists; null for nothing asked. */
  ask: ScoutAsk | null;
}) {
  const [saved] = useState(() => restored("scouting", readSaved));
  // What the sections ask the game for is asked again when the tab is shown after the data changed, not while it is
  // not on show (see `useShownVersion`).
  const shownVersion = useShownVersion(version, active);
  const [overview, setOverview] = useState<ScoutingOverview | null>(null);
  const [loading, setLoading] = useState(false);
  // How often the user had the club read again: the sections that ask the game by themselves then ask again too.
  const [refreshes, setRefreshes] = useState(0);
  const reading = shownVersion + refreshes;
  const refresh = () => {
    setRefreshes((old) => old + 1);
    void load();
  };
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<ScoutTab>(saved.tab);
  const [chosen, setChosen] = useState<Brief>(saved.brief);
  const [departureFilter, setDepartureFilter] = useState<DepartureFilter>(saved.departures);
  const [opportunities, patchOpportunities] = useBrief<OpportunityBrief>(saved.opportunities);
  const [similar, patchSimilar, setSimilar] = useBrief<SimilarBrief>(saved.similar);
  const [depthView, setDepthView] = useState<DepthView>(saved.depthView);
  const [planner, patchPlanner] = useBrief<PlannerBrief>(saved.planner);
  const [planAsk, setPlanAsk] = useState<PlanAsk | null>(null);
  const [wonderkids, patchWonderkids, setWonderkids] = useBrief<WonderkidBrief>(saved.wonderkids);
  const [quality, setQuality] = useState<QualityView>(saved.quality);
  const [watchShown, setWatchShown] = useState<WatchShown>("notices");
  const { unread } = useWatch();
  // The section each group was left on: the group opens on it again.
  const [left, setLeft] = useState<Partial<Record<ScoutGroup, ScoutTab>>>({ [groupOf(saved.tab)]: saved.tab });
  const show = useCallback((next: ScoutTab) => {
    setTab(next);
    setLeft((old) => ({ ...old, [groupOf(next)]: next }));
  }, []);
  // The player whose profile is open over the tab, and whether at what he may become.
  const [opened, setOpened] = useState<{ player: PlayerSummary; future: boolean } | null>(null);
  const setShown = useCallback((player: PlayerSummary) => setOpened({ player, future: false }), []);
  const openFuture = useCallback((player: PlayerSummary) => setOpened({ player, future: true }), []);
  const openUid = useCallback(
    (uid: number) =>
      void playersByUid([uid]).then(
        // A notice may tell of a player the game made after the lists were read.
        ([player]) => (player ? setShown(player) : saySomething(text.watch.notRead(appText.reload))),
        (e) => setError(describeError(e)),
      ),
    [setShown],
  );
  const plan = useCallback(
    ({ uid }: { uid: number }) => {
      setPlanAsk({ uid });
      show("planner");
    },
    [show],
  );
  const planPlace = useCallback(
    (place: number) => {
      setPlanAsk({ place });
      show("planner");
    },
    [show],
  );
  useEffect(() => {
    if (ask !== null) {
      setWatchShown("notices");
      show("watch");
    }
  }, [ask, show]);
  const [comparing, setComparing] = useState<CompareAsk | null>(null);
  const [reporting, setReporting] = useState<ReportAsk | null>(null);
  useSnapshot("scouting", () => ({
    tab,
    brief: chosen,
    departures: departureFilter,
    opportunities,
    similar,
    depthView,
    planner,
    wonderkids,
    quality,
  }));

  // The squad against its league's limits: read with the club, or by the planner once the league's rules are.
  const [limits, setLimits] = useState<LimitCount[] | null>(null);

  // The data version the club was read at; it is read again when the tab is shown after the data changed.
  const loadedVersion = useRef<number | null>(null);
  const loadSeq = useRef(0);

  const load = useCallback(async () => {
    const seq = ++loadSeq.current;
    loadedVersion.current = version;
    setLoading(true);
    setError(null);
    try {
      const read = await scoutingOverview();
      if (seq === loadSeq.current) {
        setOverview(read);
        setLimits(read.limits);
      }
    } catch (e) {
      if (seq === loadSeq.current) {
        setError(describeError(e));
      }
    } finally {
      if (seq === loadSeq.current) {
        setLoading(false);
      }
    }
  }, [version]);

  useEffect(() => {
    if (active && loadedVersion.current !== version) {
      void load();
    }
  }, [active, version, load]);

  // A section opens at its top, whatever the one before was scrolled to.
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    panel.current?.scrollTo({ top: 0 });
  }, [tab]);

  /** Looks for players like `player`, in the Similar players section. */
  const findSimilar = useCallback((player: PlayerSummary) => {
    setSimilar((old) => ({ ...DEFAULT_SIMILAR_BRIEF, cheaper: old.cheaper, younger: old.younger, uid: player.uid, name: player.name }));
    show("similar");
  }, [setSimilar, show]);
  /** Lists the youngsters of a nation or a club, in the Wonderkids section. */
  const findYoungsters = useCallback(
    (from: Partial<WonderkidBrief>) => {
      setWonderkids({ ...DEFAULT_WONDERKID_BRIEF, maxAge: "19", order: "potential", nation: null, club: null, ...from });
      show("wonderkids");
    },
    [setWonderkids, show],
  );
  const foreign = useMemo(() => (limits === null ? null : foreignCount(limits)), [limits]);

  // A position the editor does not list (after an update, say) falls back to where the squad needs a player most.
  const position =
    overview === null || overview.positions.some((p) => p.key === chosen.position)
      ? chosen.position
      : defaultPosition(overview);
  const brief = useMemo<Brief>(() => ({ ...chosen, position }), [chosen, position]);
  const patchBrief = useCallback((patch: Partial<Brief>) => setChosen({ ...brief, ...patch }), [brief]);
  const advise = useCallback(
    (key: string) => {
      patchBrief({ position: key, inPossession: "", outOfPossession: "" });
      show("recommend");
    },
    [patchBrief, show],
  );

  const className = ["workspace", "scouting", !active && "inactive"].filter(Boolean).join(" ");

  if (overview === null) {
    return (
      <div className={className}>
        <div className="scout-main">
          {error && <div className="banner scout-banner">{error}</div>}
          {loading ? (
            <p className="empty">{text.reading}</p>
          ) : (
            error && (
              <div className="scout-header">
                <button type="button" onClick={() => void load()}>
                  {text.refresh}
                </button>
              </div>
            )
          )}
        </div>
      </div>
    );
  }

  const { report } = overview;
  const wage = overview.wageRoom ?? overview.wageBudget;
  const group = groupOf(tab);
  const openGroup = (id: ScoutGroup) => show(left[id] ?? GROUPS[id][0]);

  return (
    <div className={className}>
      <div className="scout-main">
        <div className="scout-header">
          <span className="scout-club">
            <WithPicture
              picture={<ClubLogo uid={overview.club.uid} name={overview.club.name} size={PICTURE_SIZE.clubRowLogo} />}
            >
              <span className="name-text">{overview.club.name}</span>
            </WithPicture>
            {overview.formation !== null && (
              <span className="scout-formation">{text.header.formation(overview.formation)}</span>
            )}
          </span>
          <dl className="scout-figures">
            <div>
              <dt>{text.header.transferBudget}</dt>
              <dd>{overview.transferBudget === null ? text.none : formatMoney(overview.transferBudget)}</dd>
            </div>
            <div>
              <dt>{overview.wageRoom !== null ? text.header.wageRoom : text.header.wageBudget}</dt>
              <dd>{wage === null ? text.none : `${formatWage(wage)}${wagePerPeriodShort}`}</dd>
            </div>
            {foreign !== null && (
              <div data-bad={foreign.count > foreign.most || undefined} data-figure="foreign">
                <dt>{competitionsText.who[foreign.who]}</dt>
                <dd>{`${formatNumber(foreign.count)} / ${formatNumber(foreign.most)}`}</dd>
              </div>
            )}
            <div>
              <dt>{text.header.squad}</dt>
              <dd>{text.header.players(report.size)}</dd>
            </div>
            <div data-figure="age">
              <dt>{text.header.averageAge}</dt>
              <dd>
                {report.averageAge === null ? text.none : formatNumber(report.averageAge, { maximumFractionDigits: 1 })}
              </dd>
            </div>
          </dl>
          <button
            type="button"
            className="scout-refresh"
            data-tip={text.refreshTitle}
            disabled={loading}
            onClick={refresh}
          >
            {loading ? text.reading : text.refresh}
          </button>
        </div>

        {error && <div className="banner scout-banner">{error}</div>}

        <div className="scout-subtabs">
          <div className="scout-groups" role="group" aria-label={text.tabs.label}>
            {GROUP_IDS.map((id) => (
              <button
                key={id}
                type="button"
                data-id={id}
                data-group={id}
                aria-pressed={id === group}
                onClick={() => openGroup(id)}
                onKeyDown={(event) => onArrows(event, GROUP_IDS, id, openGroup)}
              >
                {text.tabs.groups[id]}
                {id === "watch" && unread > 0 && (
                  <span className="scout-badge watch-unread">{formatNumber(unread)}</span>
                )}
              </button>
            ))}
          </div>
          {GROUPS[group].length > 1 && (
            <div className="scout-sections" role="tablist" aria-label={text.tabs.groups[group]}>
              {GROUPS[group].map((id) => (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  data-id={id}
                  data-tab={id}
                  aria-selected={tab === id}
                  tabIndex={tab === id ? 0 : -1}
                  onClick={() => show(id)}
                  onKeyDown={(event) => onArrows(event, GROUPS[group], id, show)}
                >
                  {text.tabs[id]}
                  {id === "departures" && <span className="scout-badge">{report.departures.length}</span>}
                </button>
              ))}
            </div>
          )}
        </div>

        <div ref={panel} className="scout-panel" role="tabpanel" aria-label={text.tabs[tab]}>
          <Planner
            version={reading}
            hidden={tab !== "planner"}
            brief={planner}
            onBrief={patchPlanner}
            ask={planAsk}
            onLimits={setLimits}
            onOpen={setShown}
            onCompare={setComparing}
            onSimilar={findSimilar}
            onReport={setReporting}
          />
          <Recommendations
            overview={overview}
            version={shownVersion}
            brief={brief}
            onBrief={patchBrief}
            onOpen={setShown}
            onCompare={setComparing}
            onSimilar={findSimilar}
            onReport={setReporting}
            onPlan={plan}
            hidden={tab !== "recommend"}
          />
          <Opportunities
            overview={overview}
            version={shownVersion}
            brief={opportunities}
            onBrief={patchOpportunities}
            onOpen={setShown}
            onCompare={setComparing}
            onSimilar={findSimilar}
            onReport={setReporting}
            onPlan={plan}
            hidden={tab !== "opportunities"}
          />
          <Similar
            overview={overview}
            version={shownVersion}
            brief={similar}
            onBrief={patchSimilar}
            onOpen={setShown}
            onCompare={setComparing}
            onReport={setReporting}
            onPlan={plan}
            hidden={tab !== "similar"}
          />
          {tab === "tactic" && <Tactic report={report} onOpen={setShown} onPlan={planPlace} />}
          {tab === "depth" && (
            <Depth report={report} view={depthView} onView={setDepthView} onOpen={setShown} onAdvice={advise} />
          )}
          <Kids
            overview={overview}
            version={reading}
            brief={wonderkids}
            onBrief={patchWonderkids}
            onOpen={setShown}
            onFuture={openFuture}
            onSimilar={findSimilar}
            onPlan={plan}
            hidden={tab !== "wonderkids"}
          />
          <Youth version={reading} hidden={tab !== "youth"} onOpen={setShown} />
          <Quality
            version={reading}
            hidden={tab !== "quality"}
            view={quality}
            onView={setQuality}
            club={overview.club.uid}
            nation={overview.club.nationUid}
            onFind={findYoungsters}
            onOpenPlayer={openUid}
          />
          {tab === "watch" && (
            <Watch
              version={reading}
              shown={watchShown}
              onShow={setWatchShown}
              onOpen={setShown}
              onOpenUid={openUid}
              onSimilar={findSimilar}
              onPlan={plan}
            />
          )}
          {tab === "departures" && (
            <Departures
              departures={report.departures}
              filter={departureFilter}
              onFilter={setDepartureFilter}
              onOpen={setShown}
              onReplace={findSimilar}
            />
          )}
        </div>
      </div>

      {opened && (
        <PlayerDialog
          player={opened.player}
          future={opened.future}
          version={shownVersion}
          onClose={() => setOpened(null)}
        />
      )}
      {comparing && (
        <ScoutCompare
          {...comparing}
          roles={overview.roles}
          positions={overview.positions}
          onClose={() => setComparing(null)}
        />
      )}
      {reporting && (
        <ScoutReport
          {...reporting}
          roles={overview.roles}
          gameDate={gameDate}
          onSimilar={findSimilar}
          onClose={() => setReporting(null)}
        />
      )}
    </div>
  );
}

/**
 * How many foreigners, or players from outside the EU, the squad has against what its league allows it; null for no such
 * limit. Of two (Türkiye limits foreigners over 24 as well) the one that allows more is the one for all of them.
 */
function foreignCount(limits: readonly LimitCount[]) {
  const [widest] = limits
    .flatMap((limit) => {
      const who = foreignLimit(limit);
      return who !== null && limit.atMost && limit.scope === "squad"
        ? [{ who, count: limit.members.length, most: limit.value }]
        : [];
    })
    .sort((a, b) => b.most - a.most);
  return widest ?? null;
}

/** Drawn again only when what it is given changes, not whenever the app around it is. */
export const ScoutingBrowser = memo(ScoutingBrowserView);
