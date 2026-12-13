package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.PlayerControllerAi;
import forge.card.MagicColor;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.function.Consumer;

public final class ArtifactManaTrace extends SimulationTest {
    private Game fixture(String... permanents) {
        Game game = initAndCreateGame();
        Player player = game.getPlayers().getFirst();
        player.setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        for (String card : permanents) addCard(card, player);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        return game;
    }

    private static Card find(Player player, ZoneType zone, String name) {
        return player.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).findFirst().orElseThrow();
    }

    private static void cast(Game game, Player player, Card card) {
        announce(game, player, card.getFirstSpellAbility(), ignored -> {});
        resolve(game);
    }

    private static void announce(Game game, Player player, SpellAbility ability, Consumer<SpellAbility> targets) {
        ability.setActivatingPlayer(player);
        game.getPhaseHandler().setPriority(player);
        if (!((PlayerControllerAi) player.getController()).playWithRollback(ability, targets)) {
            throw new AssertionError("could not announce " + ability);
        }
    }

    private static void resolve(Game game) {
        for (int step = 0; step < 12; step++) {
            game.getAction().checkStateEffects(true);
            game.getStack().addAllTriggeredAbilitiesToStack();
            if (game.getStack().isEmpty()) return;
            game.getStack().resolveStack();
        }
        throw new AssertionError("the stack did not settle");
    }

    private static int colors(Player player, Card host) {
        SpellAbility ability = host.getManaAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.ManaReflected).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        int mask = 0;
        for (String color : CardUtil.getReflectableManaColors(ability)) mask |= MagicColor.fromName(color);
        return mask;
    }

    private static boolean canActivate(SpellAbility mana, Player player) {
        mana.setActivatingPlayer(player);
        return mana.canPlay() && mana.checkRestrictions(player);
    }

    private void mana() {
        Game game = fixture();
        Player caster = game.getPlayers().getFirst();
        addCardToZone("Lightning Helix", caster, ZoneType.Hand);
        cast(game, caster, addCardToZone("Chrome Mox", caster, ZoneType.Hand));
        Card chrome = find(caster, ZoneType.Battlefield, "Chrome Mox");
        int imprinted = colors(caster, chrome);
        System.out.printf("TRACE artifact-mana|chrome|white|%b|red|%b%n",
                (imprinted & MagicColor.WHITE) != 0, (imprinted & MagicColor.RED) != 0);
        game.getAction().moveToHand(chrome, null);
        cast(game, caster, find(caster, ZoneType.Hand, "Chrome Mox"));
        System.out.printf("TRACE artifact-mana|chrome-new-visit|red|%b%n",
                (colors(caster, find(caster, ZoneType.Battlefield, "Chrome Mox")) & MagicColor.RED) != 0);

        Game opal = fixture("Mox Opal", "Ornithopter");
        Player owner = opal.getPlayers().getFirst();
        SpellAbility any = find(owner, ZoneType.Battlefield, "Mox Opal").getManaAbilities().getFirst();
        boolean two = canActivate(any, owner);
        addCard("Memnite", owner);
        opal.getAction().checkStateEffects(true);
        System.out.printf("TRACE artifact-mana|opal|two|%b|three|%b%n", two, canActivate(any, owner));

        Game spire = fixture("Spire of Industry");
        Player controller = spire.getPlayers().getFirst();
        controller.setLife(20, null);
        SpellAbility colored = find(controller, ZoneType.Battlefield, "Spire of Industry").getManaAbilities()
                .stream().filter(sa -> "Any".equals(sa.getParam("Produced"))).findFirst().orElseThrow();
        boolean zero = canActivate(colored, controller);
        addCard("Ornithopter", controller);
        spire.getAction().checkStateEffects(true);
        boolean one = canActivate(colored, controller);
        colored.getManaPart().setExpressChoice("U");
        if (!ComputerUtil.playNoStack(controller, colored, spire, false)) throw new AssertionError("could not tap Spire");
        System.out.printf("TRACE artifact-mana|spire|zero|%b|one|%b|life|%d%n", zero, one, controller.getLife());
    }

    private void tutors() {
        Game matched = fixture("Swamp", "Swamp");
        Player actor = matched.getPlayers().getFirst();
        addCardToZone("Dark Ritual", actor, ZoneType.Hand);
        addCardToZone("Dark Ritual", actor, ZoneType.Library);
        addCardToZone("Tendrils of Agony", actor, ZoneType.Library);
        cast(matched, actor, addCardToZone("Infernal Tutor", actor, ZoneType.Hand));
        System.out.printf("TRACE artifact-mana|infernal-match|%d|%s%n",
                actor.getCardsIn(ZoneType.Hand).size(), actor.getCardsIn(ZoneType.Hand).getLast().getName());

        Game empty = fixture("Swamp", "Swamp");
        Player hellbent = empty.getPlayers().getFirst();
        addCardToZone("Tendrils of Agony", hellbent, ZoneType.Library);
        cast(empty, hellbent, addCardToZone("Infernal Tutor", hellbent, ZoneType.Hand));
        System.out.printf("TRACE artifact-mana|infernal-empty|%s%n", hellbent.getCardsIn(ZoneType.Hand).getFirst().getName());

        Game wished = fixture("Mountain", "Mountain");
        Player wisher = wished.getPlayers().getFirst();
        addCardToZone("Grizzly Bears", wisher, ZoneType.Sideboard);
        addCardToZone("Tendrils of Agony", wisher, ZoneType.Sideboard);
        cast(wished, wisher, addCardToZone("Burning Wish", wisher, ZoneType.Hand));
        System.out.printf("TRACE artifact-mana|wish|%s|%s%n", wisher.getCardsIn(ZoneType.Hand).getFirst().getName(),
                wisher.getCardsIn(ZoneType.Exile).getFirst().getName());
    }

    private void permanentAbilities() {
        Game game = fixture("Giant's Boulder", "Mountain", "Mountain", "Mountain", "Mountain", "Mountain", "Mountain", "Mountain");
        Player actor = game.getPlayers().getFirst();
        Player opponent = game.getPlayers().getLast();
        Card forest = addCard("Forest", opponent);
        SpellAbility destruction = find(actor, ZoneType.Battlefield, "Giant's Boulder").getSpellAbilities()
                .stream().filter(sa -> sa.getApi() == ApiType.Destroy).findFirst().orElseThrow();
        announce(game, actor, destruction, sa -> sa.getTargets().add(forest));
        resolve(game);
        System.out.printf("TRACE artifact-mana|boulder|%s|%s%n", actor.getCardsIn(ZoneType.Graveyard).getFirst().getName(),
                opponent.getCardsIn(ZoneType.Graveyard).getFirst().getName());

        Game protectedSpells = fixture("Hexing Squelcher", "Mountain", "Grizzly Bears");
        Player caster = protectedSpells.getPlayers().getFirst();
        Player target = protectedSpells.getPlayers().getLast();
        target.setLife(20, null);
        addCard("Island", target);
        addCard("Island", target);
        SpellAbility bolt = addCardToZone("Lightning Bolt", caster, ZoneType.Hand).getFirstSpellAbility();
        announce(protectedSpells, caster, bolt, sa -> sa.getTargets().add(target));
        SpellAbility onStack = protectedSpells.getStack().peekAbility();
        SpellAbility counter = addCardToZone("Counterspell", target, ZoneType.Hand).getFirstSpellAbility();
        announce(protectedSpells, target, counter, sa -> sa.getTargets().add(onStack));
        resolve(protectedSpells);
        System.out.printf("TRACE artifact-mana|squelcher|opponent-life|%d%n", target.getLife());
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; batch++) {
            Game[] games = new Game[100];
            for (int i = 0; i < games.length; i++) {
                Game game = games[i] = fixture("Mox Opal", "Spire of Industry", "Ornithopter", "Memnite");
                Player actor = game.getPlayers().getFirst();
                addCardToZone("Lightning Bolt", actor, ZoneType.Hand);
                addCardToZone("Shock", actor, ZoneType.Hand);
            }
            long start = System.nanoTime();
            for (Game game : games) {
                Player actor = game.getPlayers().getFirst();
                Player target = game.getPlayers().getLast();
                for (String name : new String[]{"Lightning Bolt", "Shock"}) {
                    Card card = find(actor, ZoneType.Hand, name);
                    announce(game, actor, card.getFirstSpellAbility(), sa -> sa.getTargets().add(target));
                    resolve(game);
                }
                if (actor.getLife() != 19 || target.getLife() != 15) {
                    throw new AssertionError("the two artifact mana payments should cost one life and deal five");
                }
            }
            long elapsed = System.nanoTime() - start;
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new ArtifactManaTrace();
            trace.initializeModel();
            if (args.length == 1 && args[0].equals("--bench")) {
                trace.benchmark();
                return;
            }
            trace.mana();
            trace.tutors();
            trace.permanentAbilities();
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
