package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.Spell;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.Map;

public final class KnowledgePoolTrace extends SimulationTest {
    private static final String POOL = "Knowledge Pool";
    private static final String TEFERI = "Teferi, Time Raveler";

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private static void resolve(Game game) {
        game.getStack().resolveStack();
        finish(game);
    }

    private Card castPermanent(Game game, Player actor, String name) {
        Card card = addCardToZone(name, actor, ZoneType.Hand);
        SpellAbility spell = card.getFirstSpellAbility();
        spell.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(spell, actor, game)) throw new AssertionError("cast " + name);
        finish(game);
        resolve(game);
        return actor.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void setChoices(Game game, Player player, boolean decline) {
        player.dangerouslySetController(new PlayerControllerAi(game, player, player.getLobbyPlayer()) {
            @Override
            public boolean confirmTrigger(WrappedAbility trigger) {
                return true;
            }

            @Override
            public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                    List<String> options, Card shown, Map<String, Object> params) {
                return !decline || sa.getApi() != ApiType.Play;
            }

            @Override
            public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                    DelayedReveal reveal, SpellAbility sa, String title, boolean optional,
                    Player targetedPlayer, Map<String, Object> params) {
                if (decline && sa.getApi() == ApiType.Play) return null;
                return options.isEmpty() ? null : options.getFirst();
            }

            @Override
            public boolean playSaFromPlayEffect(SpellAbility sa) {
                sa.setActivatingPlayer(player);
                return !decline && sa.canPlay() && ComputerUtil.playStack(sa, player, game);
            }
        });
    }

    private void runPool(String label) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        setChoices(game, actor, false);
        setChoices(game, opponent, label.equals("declined"));
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card giant = addCardToZone("Hill Giant", actor, ZoneType.Library);
        for (String name : List.of("Island", "Plains")) addCardToZone(name, actor, ZoneType.Library);
        for (String name : List.of("Forest", "Mountain", "Island")) addCardToZone(name, opponent, ZoneType.Library);
        Card shock = addCardToZone("Shock", opponent, ZoneType.Hand);
        addCards("Mountain", 1, opponent);
        if (label.equals("blocked")) {
            addCards("Plains", 1, actor);
            addCards("Island", 2, actor);
            castPermanent(game, actor, TEFERI);
        }
        addCards("Forest", 6, actor);
        Card pool = castPermanent(game, actor, POOL);
        resolve(game);
        System.out.printf("TRACE pool|%s|entry|%d|%d%n", label,
                actor.getCardsIn(ZoneType.Exile).size(), opponent.getCardsIn(ZoneType.Exile).size());

        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent);
        game.getPhaseHandler().setPriority(opponent);
        SpellAbility spell = shock.getFirstSpellAbility();
        spell.setActivatingPlayer(opponent);
        if (!((PlayerControllerAi) opponent.getController()).playWithRollback(spell,
                sa -> sa.getTargets().add(actor))) throw new AssertionError("cast Shock");
        finish(game);
        if (label.equals("left")) game.getAction().moveToGraveyard(pool, null);
        if (label.equals("countered")) {
            addCards("Island", 6, actor);
            addCardToZone("Island", actor, ZoneType.Library);
            Card decree = addCardToZone("Decree of Silence", actor, ZoneType.Hand);
            SpellAbility cycle = decree.getSpellAbilities().stream().filter(SpellAbility::isCycling)
                    .findFirst().orElseThrow();
            cycle.setActivatingPlayer(actor);
            if (!ComputerUtil.playStack(cycle, actor, game)) throw new AssertionError("cycle Decree");
            finish(game);
            resolve(game);
            resolve(game);
        }
        resolve(game);
        boolean onStack = !game.getStack().isEmpty()
                && game.getStack().peekAbility().isSpell()
                && game.getStack().peekAbility().getHostCard().equals(giant);
        boolean shockExiled = opponent.getCardsIn(ZoneType.Exile).contains(shock);
        boolean giantExiled = actor.getCardsIn(ZoneType.Exile).contains(giant);
        System.out.printf("TRACE pool|%s|offer|%b|%b|%b%n", label, onStack, shockExiled, giantExiled);
        while (!game.getStack().isEmpty()) resolve(game);
        System.out.printf("TRACE pool|%s|result|%b|%d%n", label,
                opponent.getCardsIn(ZoneType.Battlefield).stream()
                        .anyMatch(card -> card.equals(giant) && card.getOwner().equals(actor)), actor.getLife());
    }

    private void teferiMinus(String label) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        addCards("Island", 2, actor);
        addCards("Plains", 1, actor);
        addCardToZone("Plains", actor, ZoneType.Library);
        Card bears = addCard("Grizzly Bears", opponent);
        Card teferi = castPermanent(game, actor, TEFERI);
        SpellAbility loyalty = teferi.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.ChangeZone)
                .findFirst().orElseThrow();
        loyalty.setActivatingPlayer(actor);
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(loyalty,
                label.equals("none") ? null : a -> a.getTargets().add(bears))) {
            throw new AssertionError("activate Teferi's second ability");
        }
        if (label.equals("illegal")) game.getAction().exile(bears, null, null);
        resolve(game);
        System.out.printf("TRACE pool|teferi-minus|%s|%d|%d|%d%n", label,
                actor.getCardsIn(ZoneType.Hand).size(), opponent.getCardsIn(ZoneType.Hand).size(),
                teferi.getCounters(CounterEnumType.LOYALTY));
    }

    private void teferiPlus() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card divination = addCardToZone("Divination", actor, ZoneType.Hand);
        addCards("Island", 2, actor);
        addCards("Plains", 1, actor);
        Card teferi = castPermanent(game, actor, TEFERI);
        SpellAbility loyalty = teferi.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Effect)
                .findFirst().orElseThrow();
        loyalty.setActivatingPlayer(actor);
        if (!ComputerUtil.playStack(loyalty, actor, game)) throw new AssertionError("activate Teferi's first ability");
        game.getAction().moveToGraveyard(teferi, null);
        resolve(game);
        game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, opponent);
        game.getPhaseHandler().setPriority(actor);
        Spell spell = (Spell) divination.getFirstSpellAbility();
        spell.setActivatingPlayer(actor);
        Card eligible = spell.canPlayFromHost();
        boolean canCast = eligible != null && spell.checkRestrictions(eligible, actor);
        System.out.printf("TRACE pool|teferi-plus|opposing-turn|%b%n", canCast);

        game.getCleanup().executeUntil(actor);
        game.getPhaseHandler().devModeSet(PhaseType.UPKEEP, actor);
        game.getPhaseHandler().setPriority(actor);
        eligible = spell.canPlayFromHost();
        boolean expired = eligible == null || !spell.checkRestrictions(eligible, actor);
        System.out.printf("TRACE pool|teferi-plus|next-turn-expired|%b%n", expired);
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Game game = initAndCreateGame();
            Player actor = game.getPlayers().getFirst();
            Player opponent = game.getPlayers().getLast();
            setChoices(game, actor, false);
            setChoices(game, opponent, false);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
            Card giant = addCardToZone("Hill Giant", actor, ZoneType.Library);
            for (String name : List.of("Island", "Plains")) addCardToZone(name, actor, ZoneType.Library);
            for (String name : List.of("Forest", "Mountain", "Island")) addCardToZone(name, opponent, ZoneType.Library);
            addCardToZone("Shock", opponent, ZoneType.Hand);
            addCards("Mountain", 1, opponent);
            addCards("Plains", 1, actor);
            addCards("Island", 2, actor);
            castPermanent(game, actor, TEFERI);
            addCards("Forest", 6, actor);
            castPermanent(game, actor, POOL);
            resolve(game);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, opponent);
            game.getPhaseHandler().setPriority(opponent);
            Card[] memnites = new Card[100];
            for (int i = 0; i < memnites.length; ++i) {
                memnites[i] = addCardToZone("Memnite", opponent, ZoneType.Hand);
            }
            if (!game.getStack().isEmpty()) {
                throw new AssertionError("bench setup left on stack: " + game.getStack().peekAbility().getStackDescription());
            }
            long start = System.nanoTime();
            for (int i = 0; i < memnites.length; ++i) {
                Card card = memnites[i];
                SpellAbility spell = card.getFirstSpellAbility();
                spell.setActivatingPlayer(opponent);
                if (!spell.canPlay()
                        || !((PlayerControllerAi) opponent.getController()).playWithRollback(spell, null)) {
                    throw new AssertionError("cast Memnite " + i + " with stack size " + game.getStack().size());
                }
                finish(game);
                resolve(game);
            }
            long elapsed = System.nanoTime() - start;
            long exiled = opponent.getCardsIn(ZoneType.Exile).stream()
                    .filter(c -> c.getName().equals("Memnite")).count();
            if (!game.getStack().isEmpty() || opponent.getCardsIn(ZoneType.Hand).size() != 1
                    || exiled != 100 || !actor.getCardsIn(ZoneType.Exile).contains(giant)) {
                throw new AssertionError("unexpected Knowledge Pool end state");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            KnowledgePoolTrace trace = new KnowledgePoolTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            for (String label : List.of("open", "declined", "blocked", "left", "countered")) trace.runPool(label);
            for (String label : List.of("none", "bounce", "illegal")) trace.teferiMinus(label);
            trace.teferiPlus();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand("Teferi, Time Raveler + Knowledge Pool");
            System.out.println("Java passed the original Teferi, Time Raveler + Knowledge Pool combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
