import java.nio.file.*;
import java.util.*;
import javax.xml.parsers.DocumentBuilderFactory;
import org.w3c.dom.*;

class VerifyReference {
    private static final String LICH_FIXTURE = "forge.gamesimulationtests.comprehensiverules.ComprehensiveRulesSection104."
            + "test_104_3f_if_a_player_would_win_and_lose_simultaneously_he_loses";

    private static boolean lichFixtureFailure(Element method, String id, String upstreamStatus) {
        if (!id.equals(LICH_FIXTURE) || !"disabled".equals(upstreamStatus)
                || !"FAIL".equals(method.getAttribute("status"))) return false;
        var exception = (Element) method.getElementsByTagName("exception").item(0);
        if (exception == null || !exception.getAttribute("class").equals("java.lang.RuntimeException")) return false;
        var message = exception.getElementsByTagName("message").item(0);
        var stack = exception.getElementsByTagName("full-stacktrace").item(0);
        return message != null && message.getTextContent().strip().matches(
                "java\\.lang\\.IllegalStateException: Don't know how to make Lifelink \\([0-9]+\\) target anything")
                && stack != null && stack.getTextContent().contains("GameWrapper.runGame(");
    }

    public static void main(String[] args) throws Exception {
        Map<String, String> expected = new TreeMap<>();
        for (String line: Files.readAllLines(Path.of(args[0]))) {
            String[] fields = line.split("\t");
            if (fields.length == 3) expected.put(fields[0], fields[2]);
        }
        var factory = DocumentBuilderFactory.newInstance();
        factory.setFeature("http://apache.org/xml/features/disallow-doctype-decl",true);
        var report = factory.newDocumentBuilder().parse(args[1]);
        var methods = report.getElementsByTagName("test-method");
        Set<String> actual = new TreeSet<>();
        Set<String> fixtureFailures = new TreeSet<>();
        int invocations=0;
        for (int i=0; i<methods.getLength(); i++) {
            Element method=(Element)methods.item(i);
            if (method.hasAttribute("is-config")) continue;
            String id=((Element)method.getParentNode()).getAttribute("name")+"."+method.getAttribute("name");
            if (lichFixtureFailure(method, id, expected.get(id))) {
                fixtureFailures.add(id);
                continue;
            }
            if (!"PASS".equals(method.getAttribute("status")) || !expected.containsKey(id))
                throw new AssertionError("Unexpected Java result for "+id);
            actual.add(id);
            invocations++;
        }
        Set<String> reported = new TreeSet<>(actual);
        if (!Collections.disjoint(actual, fixtureFailures))
            throw new AssertionError("Unexpected repeat of a known fixture failure");
        reported.addAll(fixtureFailures);
        if (reported.isEmpty() || !reported.equals(expected.keySet())) {
            expected.keySet().removeAll(reported);
            throw new AssertionError("Missing Java results "+expected.keySet());
        }
        if (args.length > 2 && Integer.parseInt(args[2]) != (fixtureFailures.isEmpty() ? 0 : 1))
            throw new AssertionError("Unexpected TestNG exit status " + args[2]);
        for (String id : fixtureFailures)
            System.out.printf("Reproduced original Java fixture failure for %s (cannot attach Lifelink).%n", id);
        System.out.printf("Verified %d original Java methods (%d invocations) against their passing Rust ports.%n",actual.size(),invocations);
    }
}
