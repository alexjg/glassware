# Hunches

This file is a bunch of vague thoughts and ideas I have about this approach.

## Transitive Links

It would be nice if we could query the codebase for "all code which isn't covered by a requirement". How would we implement this? One way would be to require every piece of code which implements some requirement to carry an annotation to the effect that it does in fact implement that requirement. In most codebases this would pretty quickly result in some parts of the code such as shared domain models, which are used by many feature implementations, carrying many annotations. Probably more likely is that people would not annotate these pieces of code with every implementation they refer to.

Another way of implementing this would be to perform some kind of static analysis on the code and automatically annotate common code with all the annotations of other code which calls it. This would a) be an enormous lift, requiring implementing static analysis tools for all langauges and b) not even work in many languages which are very dynamic, like JavaScript.

I think there might be a nicer way to approach this though. Rather than requiring that every piece of code be covered by a requirement, we add some other category of annotation (i've been calling it "design"). This annotation is used to annotate a document which describes the architecture of the codebase (i.e. not a requirement or necessarily a specification, but more like developer docs) and then code which implements it is annotated as implementing the design.

I think the general pattern here is that when there are abstract concepts embodied in the code, we should reify them in a prose document which describes what that concept is. This also applies for e.g. code which implements a test harness, and so doesn't directly test a feature.
