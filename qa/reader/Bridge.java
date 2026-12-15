package io.mnemosyne;

import java.io.*;
import java.util.*;
import java.nio.charset.StandardCharsets;
import okhttp3.*;
import io.modelcontextprotocol.spec.McpSchema.CallToolRequest;
import io.modelcontextprotocol.spec.McpSchema.TextContent;
import org.apache.pdfbox.pdmodel.*;
import org.apache.pdfbox.pdmodel.font.*;
import org.apache.poi.xwpf.usermodel.XWPFDocument;
import org.apache.poi.xssf.usermodel.XSSFWorkbook;

public class Bridge {
    static final Map<String,byte[]> files = new LinkedHashMap<>();
    static final String[] names={"record.pdf","report.docx","counts.xlsx","unicode.txt","sample.md","record.json","budget.csv","article.bib"};
    static final Map<String,Object> paper = Map.of("key","PARENT01","data",Map.of("itemType","book","title","Transport and choice"));
    static final List<Map<String,Object>> items = new ArrayList<>();
    static void generate() throws Exception {
        var b = new ByteArrayOutputStream();
        try (var pdf = new PDDocument()) {
            var font = new PDType1Font(Standard14Fonts.FontName.HELVETICA);
            for (int pageNum=1; pageNum<=3; pageNum++) {
                var page = new PDPage();
                pdf.addPage(page);
                if (pageNum==2) continue;
                try (var out = new PDPageContentStream(pdf,page)) {
                    out.beginText(); out.setFont(font,10); out.setLeading(12); out.newLineAtOffset(25,755);
                    for(int i=1;i<=(pageNum==1?55:1);i++) {
                       out.showText("Survey on public transit services in 2026. Page " + pageNum + " row " + i);
                       out.newLine();
                    }
                    out.endText();
                }
            }
            pdf.save(b);
        }
        files.put("ATTACH01", b.toByteArray()); b.reset();
        try (var doc=new XWPFDocument()){
            doc.createParagraph().createRun().setText("Transit findings");
            doc.createTable(1,1).getRow(0).getCell(0).setText("Evidence");
            doc.write(b);
        }
        files.put("ATTACH02",b.toByteArray());b.reset();
        try (var book=new XSSFWorkbook()){
            var row=book.createSheet("Demand").createRow(2);
            row.createCell(3).setCellValue(122);
            book.write(b);
        }
        files.put("ATTACH03",b.toByteArray());
        var texts=List.of("x".repeat(2047)+"📚北京 | Bakı","# Market","{\"year\":2026}","km,trips\n5,10","@book{sample}");
        for(int i=0;i<texts.size();i++)files.put("ATTACH0"+(i+4),texts.get(i).getBytes(StandardCharsets.UTF_8));
        int i=0;
        for(var key:files.keySet()){
            var name=names[i++];
            items.add(Map.of("key",key,"data",Map.of("title",name,"filename",name,"itemType","attachment","linkMode","imported_file","parentItem","PARENT01","contentType","application/octet-stream")));
        }
    }

    static Response response(Request request) throws IOException {
        var url=request.url(); var path=url.encodedPath();
        if (!request.method().equals("GET") || !path.startsWith("/groups/42/items/")) throw new AssertionError(path);
        String suffix=path.substring("/groups/42/items/".length());
        byte[] body;
        if (suffix.equals("PARENT01/children")) body=Zotero.JSON.writeValueAsBytes(items);
        else if(suffix.equals("PARENT01")){
            if("bibtex".equals(url.queryParameter("format")))body=("@book{test,\n title={北京 | Bakı},\n note={"+"M".repeat(5000)+"}\n}\n").getBytes(StandardCharsets.UTF_8);
            else body=Zotero.JSON.writeValueAsBytes(paper);
        } else if(suffix.endsWith("/file"))body=files.get(suffix.substring(0,8));
        else body=Zotero.JSON.writeValueAsBytes(items.stream().filter(x->x.get("key").equals(suffix)).findFirst().orElseThrow());
        return new Response.Builder().request(request).protocol(Protocol.HTTP_1_1).code(200).message("OK")
            .body(ResponseBody.create(body,null)).build();
    }
    public static void main(String[] args) throws Exception {
        generate();
        var client=new OkHttpClient.Builder().addInterceptor(chain -> response(chain.request()));
        var tools=new ResearchTools(new Zotero(HttpUrl.get("https://fixture.invalid"),"",client),Map.of("group:42","/groups/42"));
        var stdin = new BufferedReader(new InputStreamReader(System.in,StandardCharsets.UTF_8));
        for (String line; (line=stdin.readLine())!=null;) {
            var req=Zotero.JSON.readTree(line);
            if(!req.has("id"))continue;
            Object reply;
            if(req.path("method").asText().equals("initialize")){
                reply=Map.of("protocolVersion","2025-03-26","serverInfo",Map.of("name","MNEMOSYNE","version","0.1.0"),"capabilities",Map.of("tools",Map.of()));
            } else {
                var p=req.path("params");
                String name=p.path("name").asText();
                var spec=tools.specifications().stream().filter(s->s.tool().name().equals(name)).findFirst().orElseThrow();
                Map<String,Object> input=Zotero.JSON.convertValue(p.path("arguments"),Map.class);
                var result=spec.callHandler().apply(null,new CallToolRequest(name,input));
                String text=((TextContent)result.content().getFirst()).text();
                if (Boolean.TRUE.equals(result.isError()))throw new AssertionError(text);
                reply=Map.of("content",List.of(Map.of("type","text","text",text)));
            }
            System.out.println(Zotero.JSON.writeValueAsString(Map.of("id",req.path("id"),"jsonrpc","2.0","result",reply)));
        }
    }
}
