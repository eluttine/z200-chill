M: MODULE
  DCL assoc ASSOCIATION;

  ASSOCIATE(assoc, "/tmp/z200c-association-attributes.txt");
  IF EXISTING(assoc) THEN
    DELETE(assoc);
  FI;
  CREATE(assoc);
  ASSERT EXISTING(assoc);
  ASSERT READABLE(assoc);
  ASSERT WRITEABLE(assoc);
  ASSERT NOT INDEXABLE(assoc);
  ASSERT SEQUENCIBLE(assoc);
  ASSERT NOT VARIABLE(assoc);
  MODIFY(assoc);
  DISSOCIATE(assoc);
  ASSOCIATE(assoc, "/tmp/z200c-association-attributes.txt");
  DELETE(assoc);
  DISSOCIATE(assoc);
  ASSERT NOT ISASSOCIATED(assoc);
END M;
