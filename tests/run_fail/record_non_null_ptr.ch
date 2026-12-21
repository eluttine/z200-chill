M: MODULE
  NEWMODE Box = STRUCT(p PTR, x INT);
  DCL file ACCESS Box;
  DCL value Box;
  DCL n INT;
  DCL assoc ASSOCIATION;
  value := [->n, 1];
  ASSOCIATE(assoc, "/tmp/z200c-record-non-null-ptr.bin");
  IF EXISTING(assoc) THEN DELETE(assoc); FI;
  CREATE(assoc);
  CONNECT(file, assoc);
  WRITERECORD(file, value);
END M;
