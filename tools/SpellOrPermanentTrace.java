package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.ComputerUtilCost;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.cost.Cost;
import forge.game.cost.CostPayment;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.function.Consumer;

public final class SpellOrPermanentTrace extends SimulationTest {
    private static final String SINK = "Sink into Stupor";

    private Game fixture() {
        Game game = initAndCreateGame();
        actor(game).setTeam(1);
        opponent(game).setTeam(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor(game));
        return game;
    }

    private static Player actor(Game game) { return game.getPlayers().get(1); }
    private static Player opponent(Game game) { return game.getPlayers().get(0); }

    private SpellAbility spell(Player player, String name) {
        var cast = addCardToZone(name, player, ZoneType.Hand).getFirstSpellAbility();
        cast.setActivatingPlayer(player);
        return cast;
    }

    private static void cast(SpellAbility spell, Consumer<SpellAbility> choice) {
        Player player = spell.getActivatingPlayer();
        if (!((PlayerControllerAi) player.getController()).playWithRollback(spell, choice)) {
            throw new AssertionError("Could not cast " + spell);
        }
        finish(player.getGame());
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        game.getStack().addAllTriggeredAbilitiesToStack();
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private static void trace(String scenario, String step, Card original, Game game) {
        Card card = game.findById(original.getId());
        String zone = card.getZone().getZoneType().name();
        System.out.printf("TRACE spell-or-permanent|%s|%s|%d|%s|%b|%b|%d|%d%n",
                scenario, step, game.getStack().size(), zone, card.getOwner() == actor(game),
                card.getController() == actor(game), actor(game).getLife(), opponent(game).getLife());
    }

    private void permanents() {
        for (String name : List.of("Sol Ring", "Grizzly Bears", "Glorious Anthem", "Jace Beleren",
                "Plains", "Dryad Arbor", "Wall of Denial", "Own Sol Ring")) {
            Game game = fixture();
            Player caster = actor(game);
            addCards("Island", 3, caster);
            boolean own = name.startsWith("Own ");
            Card permanent;
            if (name.equals("Jace Beleren")) {
                Player other = opponent(game);
                addCards("Island", 3, other);
                game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other);
                SpellAbility walker = spell(other, name);
                int id = walker.getHostCard().getId();
                cast(walker, sa -> {});
                resolve(game);
                permanent = game.findById(id);
                game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            } else {
                permanent = addCard(own ? name.substring(4) : name, own ? caster : opponent(game));
            }
            SpellAbility sink = spell(caster, SINK);
            finish(game);
            boolean legal = sink.canTarget(permanent);
            System.out.printf("TRACE spell-or-permanent|permanent-%s|legal|%b%n", name, legal);
            if (legal) {
                cast(sink, sa -> sa.getTargets().add(permanent));
                resolve(game);
                trace("permanent-" + name, "returned", permanent, game);
            }
        }
    }

    private void controlChanges(boolean before) {
        Game game = fixture();
        Player caster = actor(game), other = opponent(game);
        String scenario = before ? "stolen" : "regained";
        addCards("Island", 4, caster);
        addCards("Plains", 2, caster);
        addCards("Island", 4, other);
        addCard("Vedalken Orrery", other);
        Card ring = addCard("Sol Ring", caster);
        cast(spell(other, "Steal Artifact"), sa -> sa.getTargets().add(ring));
        resolve(game);
        cast(spell(caster, SINK), sa -> sa.getTargets().add(ring));
        trace(scenario, "announced", ring, game);
        if (!before) {
            Card enchantment = other.getCardsIn(ZoneType.Battlefield).stream()
                    .filter(card -> card.getName().equals("Steal Artifact")).findFirst().orElseThrow();
            cast(spell(caster, "Disenchant"), sa -> sa.getTargets().add(enchantment));
            resolve(game);
            trace(scenario, "control-changed", ring, game);
        }
        resolve(game);
        trace(scenario, "resolved", ring, game);
    }

    private void spells() {
        Game game = fixture();
        Player caster = actor(game), other = opponent(game);
        addCards("Mountain", 6, caster);
        addCards("Island", 5, other);
        SpellAbility banefire = spell(caster, "Banefire");
        Card original = banefire.getHostCard();
        banefire.setXManaCostPaid(5);
        cast(banefire, sa -> { sa.setXManaCostPaid(5); sa.getTargets().add(other); });
        SpellAbility live = game.getStack().peekAbility();
        SpellAbility sink = spell(other, SINK);
        System.out.printf("TRACE spell-or-permanent|banefire|legal|%b|%b|%b%n",
                sink.canTarget(live), spell(caster, SINK).canTarget(live), live.isCounterableBy(sink));
        cast(spell(other, "Counterspell"), sa -> sa.getTargets().add(live));
        resolve(game);
        trace("banefire", "counter-failed", original, game);
        cast(sink, sa -> sa.getTargets().add(live));
        resolve(game);
        trace("banefire", "returned", original, game);
    }

    private void copy() {
        Game game = fixture();
        Player caster = actor(game), other = opponent(game);
        addCards("Mountain", 3, caster);
        addCards("Island", 3, other);
        SpellAbility shock = spell(caster, "Shock");
        Card original = shock.getHostCard();
        cast(shock, sa -> sa.getTargets().add(other));
        SpellAbility live = game.getStack().peekAbility();
        cast(spell(caster, "Reverberate"), sa -> sa.getTargets().add(live));
        resolve(game);
        SpellAbility copy = game.getStack().peekAbility();
        if (!copy.isCopied()) throw new AssertionError("Expected a spell copy");
        cast(spell(other, SINK), sa -> sa.getTargets().add(copy));
        resolve(game);
        trace("copy", "copy-removed", original, game);
        resolve(game);
        trace("copy", "original-resolved", original, game);
    }

    private void land(String mode) {
        Game game = fixture();
        Player player = actor(game);
        player.setLife(mode.equals("short") ? 2 : 20, null);
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean payCostToPreventEffect(Cost cost, SpellAbility ability,
                    boolean alreadyPaid, FCollectionView<Player> payers) {
                return !mode.equals("decline") && ComputerUtilCost.canPayCost(cost, ability, player, true)
                        && new CostPayment(cost, ability).payComputerCosts(new AiCostDecision(player, ability, true));
            }
        });
        Card card = addCardToZone(SINK, player, ZoneType.Hand);
        var land = card.getAllPossibleAbilities(player, false).stream()
                .filter(SpellAbility::isLandAbility).findFirst().orElseThrow();
        land.setActivatingPlayer(player);
        if (!land.canPlay()) throw new AssertionError("Land face cannot be played");
        land.resolve();
        finish(game);
        Card onBoard = game.findById(card.getId());
        System.out.printf("TRACE spell-or-permanent|land-%s|played|%d|%s|%d|%b%n",
                mode, player.getLife(), onBoard.getName(), onBoard.getCMC(), onBoard.isTapped());
        Card front = game.getAction().moveToHand(onBoard, null);
        System.out.printf("TRACE spell-or-permanent|land-%s|returned|%d|%s|%d|%b%n",
                mode, player.getLife(), front.getName(), front.getCMC(), front.isTapped());
    }

    public static void main(String[] args) {
        try {
            var trace = new SpellOrPermanentTrace();
            trace.initializeModel();
            trace.permanents();
            trace.controlChanges(true);
            trace.controlChanges(false);
            trace.spells();
            trace.copy();
            for (String mode : List.of("pay", "decline", "short")) trace.land(mode);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.exit(0);
    }
}
