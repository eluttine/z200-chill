M: MODULE
  DCL a ASSOCIATION;
  DCL f1 ACCESS (0:7) CHARS;
  DCL f2 ACCESS CHARS;
  DCL line CHARS;
  DCL failed INT INIT := 0;

  ASSOCIATE(a, "/tmp/z200c-assoc-complete.txt");
  IF EXISTING(a) THEN DELETE(a); FI;
  CREATE(a);
  ASSERT EXISTING(a);
  ASSERT READABLE(a);
  ASSERT WRITEABLE(a);
  ASSERT INDEXABLE(a);
  ASSERT SEQUENCIBLE(a);
  ASSERT VARIABLE(a);

  MODIFY(a, READONLY);
  ASSERT READABLE(a);
  ASSERT NOT WRITEABLE(a);
  BEGIN
    CONNECT(f1, a, WRITEONLY, FIRST);
  END
  ON (CONNECTFAIL):
    failed := 1;
  END;
  ASSERT failed = 1;

  MODIFY(a, READWRITE);
  ASSERT READABLE(a);
  ASSERT WRITEABLE(a);

  MODIFY(a, "NOT INDEXABLE");
  ASSERT NOT INDEXABLE(a);
  BEGIN
    CONNECT(f1, a, READONLY, FIRST);
  END
  ON (CONNECTFAIL):
    failed := 2;
  END;
  ASSERT failed = 2;
  MODIFY(a, "INDEXABLE");
  ASSERT INDEXABLE(a);

  CONNECT(f1, a, READWRITE, FIRST);
  WRITERECORD(f1, "zero");
  WRITERECORD(f1, "one");
  WRITERECORD(f1, "two");
  DISCONNECT(f1);

  -- Reconnecting f2 implicitly disconnects f1.
  CONNECT(f1, a, READONLY, FIRST);
  CONNECT(f2, a, READONLY, FIRST);
  BEGIN
    DISCONNECT(f1);
  END
  ON (NOTCONNECTED):
    failed := 3;
  END;
  ASSERT failed = 3;
  READRECORD(f2, line);
  ASSERT line = "zero";

  -- Dissociate implicitly disconnects f2.
  DISSOCIATE(a);
  BEGIN
    DISCONNECT(f2);
  END
  ON (NOTCONNECTED):
    failed := 4;
  END;
  ASSERT failed = 4;

  -- Sequential WRITEONLY from FIRST truncates existing records.
  ASSOCIATE(a, "/tmp/z200c-assoc-complete.txt");
  CONNECT(f2, a, WRITEONLY, FIRST);
  WRITERECORD(f2, "new");
  DISCONNECT(f2);
  CONNECT(f2, a, READONLY, FIRST);
  READRECORD(f2, line);
  ASSERT line = "new";
  DISCONNECT(f2);
  DELETE(a);
  DISSOCIATE(a);
  WRITELINE("association complete ok");
END M;
