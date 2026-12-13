package forge.ai;

import forge.game.Game;
import forge.game.ability.AbilityKey;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.TriggerType;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class DarettiTrace {
  private static void trace(String mode, String step, Game game, Player p, Player q) {
    var values = new ArrayList<String>();
    values.add(Integer.toString(game.getStack().size()));
    for (Player seat : List.of(p, q)) {
      values.add(Integer.toString(seat.getLife()));
      for (ZoneType zone :
          List.of(
              ZoneType.Hand,
              ZoneType.Battlefield,
              ZoneType.Graveyard,
              ZoneType.Exile,
              ZoneType.Command)) {
        var names = new ArrayList<String>();
        for (Card c : seat.getCardsIn(zone)) {
          if (c.isToken() && zone == ZoneType.Battlefield) {
            names.add(
                c.getName()
                    + "/"
                    + c.getNetPower()
                    + "/"
                    + c.getNetToughness()
                    + "/"
                    + c.hasKeyword(forge.game.keyword.Keyword.DEATHTOUCH)
                    + "/"
                    + c.hasKeyword(forge.game.keyword.Keyword.LIFELINK));
            continue;
          }
          names.add(
              c.getName()
                  + (zone == ZoneType.Battlefield && c.isPlaneswalker()
                      ? "/" + c.getCounters(CounterEnumType.LOYALTY)
                      : ""));
        }
        names.sort(String::compareTo);
        values.add(String.join(",", names));
      }
      values.add(Integer.toString(seat.getCardsIn(ZoneType.Library).size()));
    }
    System.out.println("TRACE daretti-" + mode + "-" + step + "|" + String.join("|", values));
  }

  static void run(CastingTrace t) {
    for (String mode :
        List.of(
            "discard-auto",
            "discard-one",
            "discard-two",
            "exchange",
            "no-fodder",
            "target-gone",
            "countered",
            "emblem-return",
            "emblem-counter-first",
            "emblem-counter-end",
            "emblem-grave-exile",
            "emblem-bounced",
            "emblem-multiple",
            "emblem-wurm",
            "emblem-wurm-doubled")) {
      Game g = t.initAndCreateGame();
      Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
      p.setTeam(1);
      q.setTeam(0);
      p.setLife(20, null);
      q.setLife(20, null);
      g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
      boolean discard = mode.startsWith("discard"), emblem = mode.startsWith("emblem");
      boolean counter = mode.contains("counter");
      if (counter) t.addCard("Island", q);
      Card host = t.addCard("Daretti, Scrap Savant", p);
      host.addCounterInternal(CounterEnumType.LOYALTY, emblem ? 10 : 3, p, false, null, null);
      boolean wurm = mode.startsWith("emblem-wurm");
      if (wurm) t.addCards("Swamp", 3, q);
      String artifact = wurm ? "Wurmcoil Engine" : "Sol Ring";
      Card ring = !discard && !mode.equals("no-fodder") ? t.addCard(artifact, p) : null;
      Card petal = mode.equals("emblem-multiple") ? t.addCard("Lotus Petal", p) : null;
      if (wurm) t.addCard("Impact Tremors", p);
      if (mode.equals("emblem-wurm-doubled")) t.addCard("Doubling Season", p);
      Card target =
          discard || emblem ? null : t.addCardToZone("Thran Dynamo", p, ZoneType.Graveyard);
      if (discard) {
        for (String n : List.of("Mountain", "Swamp", "Sol Ring"))
          t.addCardToZone(n, p, ZoneType.Hand);
        for (int i = 0; i < 4; i++) t.addCardToZone("Plains", p, ZoneType.Library);
      }
      g.getTriggerHandler().resetActiveTriggers();
      t.finishSpyAction(g);
      var sa =
          host.getSpellAbilities().stream()
              .filter(SpellAbility::isPwAbility)
              .skip(discard ? 0 : emblem ? 2 : 1)
              .findFirst()
              .orElseThrow()
              .copy();
      sa.setActivatingPlayer(p);
      if (!((PlayerControllerAi) p.getController())
          .playWithRollback(
              sa,
              a -> {
                if (target != null) a.getSubAbility().getTargets().add(target);
              })) throw new AssertionError(mode);
      t.finishSpyAction(g);
      trace(mode, "activated", g, p, q);
      if (mode.equals("target-gone")) {
        g.getAction().exile(target, null, AbilityKey.newMap());
        t.finishSpyAction(g);
      }
      if (mode.equals("countered")) stifle(t, g, q);
      if (mode.equals("discard-one") || mode.equals("discard-two")) {
        p.runWithController(
            () -> t.finishStack(g),
            new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
              @Override
              public CardCollection chooseCardsToDiscardFrom(
                  Player who,
                  SpellAbility ability,
                  CardCollection valid,
                  int min,
                  int max,
                  CardCollectionView visible) {
                if (min != 0 || max != 2) throw new AssertionError("Daretti discard bounds");
                CardCollection result = new CardCollection();
                for (Card c : valid)
                  if (c.getName().equals("Sol Ring")
                      || mode.equals("discard-two") && c.getName().equals("Mountain"))
                    result.add(c);
                return result;
              }
            });
      } else t.finishStack(g);
      trace(mode, "resolved", g, p, q);
      if (!emblem) continue;
      if (mode.equals("emblem-bounced")) g.getAction().moveToHand(ring, null);
      else if (wurm) {
        if (!t.cast(t.addCardToZone("Murder", q, ZoneType.Hand), q, a -> a.getTargets().add(ring)))
          throw new AssertionError("Murder");
        g.getStack().resolveStack();
      } else g.getAction().moveToGraveyard(ring, null);
      if (petal != null) g.getAction().moveToGraveyard(petal, null);
      t.finishSpyAction(g);
      trace(mode, "left", g, p, q);
      if (mode.equals("emblem-counter-first")) stifle(t, g, q);
      t.finishStack(g);
      trace(mode, "death-resolved", g, p, q);
      if (mode.equals("emblem-grave-exile")) {
        Card dead =
            p.getCardsIn(ZoneType.Graveyard).stream()
                .filter(c -> c.getName().equals("Sol Ring"))
                .findFirst()
                .orElseThrow();
        g.getAction().exile(dead, null, AbilityKey.newMap());
        t.finishSpyAction(g);
      }
      g.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN, p);
      g.getTriggerHandler().runTrigger(TriggerType.Phase, AbilityKey.mapFromPlayer(p), false);
      t.finishSpyAction(g);
      trace(mode, "end-step", g, p, q);
      if (mode.equals("emblem-counter-end")) stifle(t, g, q);
      t.finishStack(g);
      trace(mode, "end-resolved", g, p, q);
    }
  }

  static void stifle(CastingTrace t, Game g, Player q) {
    var top = g.getStack().peekAbility();
    if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(top)))
      throw new AssertionError("Stifle");
    t.finishSpyAction(g);
  }
}
