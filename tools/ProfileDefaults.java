import forge.ai.AiProps;

class ProfileDefaults {
    public static void main(String[] args) {
        for (AiProps property : AiProps.values()) {
            System.out.println(property.name() + "=" + property.getDefault());
        }
    }
}
